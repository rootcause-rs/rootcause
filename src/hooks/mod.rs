//! Global hooks that change how all reports are created and formatted.
//!
//! Most programs do not need hooks. By default, each report gets the source
//! location where it was created, and is formatted with Unicode characters. Use
//! hooks to change this for the whole program, for example to add a request ID to
//! every report, to hide sensitive values, or to print reports with colors.
//!
//! To change a single report, use [`attach`], a [handler](crate::handlers), or
//! [`format_with`] instead.
//!
//! # Example
//!
//! ```
//! use rootcause::{hooks::Hooks, prelude::*};
//!
//! fn current_thread() -> String {
//!     let thread = std::thread::current();
//!     format!("thread: {}", thread.name().unwrap_or("unnamed"))
//! }
//!
//! fn main() {
//!     Hooks::new()
//!         .attachment_collector(current_thread)
//!         .install()
//!         .expect("hooks are already installed");
//!
//!     let report: Report = report!("Failed to start the worker");
//!     assert!(report.to_string().contains("thread: main"));
//! }
//! ```
//!
//! # Choosing a hook
//!
//! | Goal                                       | Method on [`Hooks`]        | Details                  |
//! | ------------------------------------------ | -------------------------- | ------------------------ |
//! | Add an attachment to every report          | [`attachment_collector`]   | [`report_creation`]      |
//! | Add attachments depending on the report    | [`report_creation_hook`]   | [`report_creation`]      |
//! | Change or hide attachments of a type       | [`attachment_formatter()`] | [`attachment_formatter`] |
//! | Change how contexts of a type are shown    | [`context_formatter()`]    | [`context_formatter`]    |
//! | Change the layout of all reports           | [`report_formatter()`]     | [`report_formatter`]     |
//!
//! The [`builtin_hooks`] module has the hooks that are active by default.
//!
//! # Installing hooks
//!
//! Install the hooks once, at the start of `main`. There is only one set of
//! hooks in a program, so a library should leave this to the program that uses
//! it.
//!
//! # When hooks run
//!
//! - Report creation hooks run once for each new report, in the order that they
//!   were added. [`context`] creates a new report with the previous one as its
//!   child, so they also run for each context that you add. Converting or cloning a
//!   report does not run them, and neither do [`context_transform`] and
//!   [`Report::from_parts_unhooked`].
//! - Formatting hooks run each time a report is formatted. They also apply to
//!   reports that were created before the hooks were installed.
//!
//! See [`report_creation_hook.rs`] and [`formatting_hooks.rs`] for complete
//! programs.
//!
//! [`attach`]: crate::Report::attach
//! [`context`]: crate::Report::context
//! [`context_transform`]: crate::Report::context_transform
//! [`Report::from_parts_unhooked`]: crate::Report::from_parts_unhooked
//! [`format_with`]: crate::Report::format_with
//! [`attachment_collector`]: Hooks::attachment_collector
//! [`report_creation_hook`]: Hooks::report_creation_hook
//! [`attachment_formatter()`]: Hooks::attachment_formatter
//! [`context_formatter()`]: Hooks::context_formatter
//! [`report_formatter()`]: Hooks::report_formatter
//! [`report_creation_hook.rs`]: https://github.com/rootcause-rs/rootcause/blob/main/examples/report_creation_hook.rs
//! [`formatting_hooks.rs`]: https://github.com/rootcause-rs/rootcause/blob/main/examples/formatting_hooks.rs

pub mod attachment_formatter;
pub mod builtin_hooks;
pub mod context_formatter;
pub mod report_creation;
pub mod report_formatter;

use alloc::{boxed::Box, vec, vec::Vec};
use core::{
    ptr::NonNull,
    sync::atomic::{AtomicPtr, Ordering},
};

use self::{
    attachment_formatter::AttachmentFormatterHook,
    builtin_hooks::location::{Location, LocationHandler, LocationHook},
    context_formatter::ContextFormatterHook,
    report_creation::{
        AttachmentCollector, ReportCreationHook, StoredReportCreationHook,
        attachment_hook_to_stored_hook, creation_hook_to_stored_hook,
    },
    report_formatter::ReportFormatter,
};

/// A set of hooks, which can be installed globally.
///
/// See the [module documentation](self) for an example, for how to choose a hook,
/// and for when the hooks run.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Debug)]
pub struct Hooks(Box<HookData>);

impl Default for Hooks {
    fn default() -> Self {
        Self::new()
    }
}

// The lifetime of an instance of the `HookData` struct is as follows:
//
// ### `Hooks`
//
// - Creation: A `HookData` is allocated using `Box::new()` when `Hooks::new()`
//   or `Hooks::new_without_locations()` is called.
// - `Hooks->GlobalHooks`: When the `install()` method is called on a `Hooks`
//   instance, the allocated `HookData` is either transferred to the global
//   hooks storage or returned back to the caller in case of an error.
// - `Hooks->HooksHandle`: When the `leak()` method is called on a `Hooks`
//   instance, the allocated `HookData` is transferred to a `HooksHandle`
//   instance.
// - Deallocation: If the `Hooks` object is dropped without calling `install()`
//   or `leak()`, then the `HookData` is deallocated and its memory is freed.
//
// ### `GlobalHooks`
//
// - Initialization: The `GlobalHooks` is initialized using a null pointer,
//   indicating that no hooks are installed initially.
// - `GlobalHooks`->`use_hooks`: The global hooks storage may be accessed by
//   multiple threads concurrently via the `use_hooks` function, which provides
//   temporary access to the `HookData`. The `HookData` must remain valid for
//   the duration of these accesses.
// - `GlobalHooks`->`HooksHandle`: When the `replace()` method is called on a
//   `HooksHandle` instance, the allocated `HookData` is transferred to the
//   global hooks storage, replacing any existing hooks. The previous hooks, if
//   any, are returned as a new `HooksHandle` instance.
// - If the `replace()` method is not called, then the `HookData` remains in
//   memory for the lifetime of the program.
//
// ### `HooksHandle`
//
// - `HooksHandle->GlobalHooks`: When the `replace()` method is called on a
//   `HooksHandle` instance, the allocated `HookData` is transferred to the
//   global hooks storage, replacing any existing hooks.
// - `HooksHandle->Hooks`: When the `reclaim()` method is called on a
//   `HooksHandle` instance, the allocated `HookData` is transferred back to a
//   `Hooks` instance, allowing further modifications or deallocation. Since the
//   `HooksHandle` instance might previously have been installed globally, the
//   `use_hooks` function might currently be accessing the same `HookData`.
//   Therefore, care must be taken to ensure that no concurrent accesses are
//   happening when reclaiming the hooks.
// - Deallocation: If the `HooksHandle` object is dropped without calling
//   `replace()` or `reclaim()`, the `HookData` is leaked.
#[derive(Debug)]
pub(crate) struct HookData {
    pub(crate) report_creation: Vec<Box<dyn StoredReportCreationHook>>,
    pub(crate) attachment_formatters: attachment_formatter::HookMap,
    pub(crate) context_formatters: context_formatter::HookMap,
    pub(crate) report_formatter: Option<Box<dyn ReportFormatter>>,
    #[allow(dead_code, reason = "only used for debugging purposes")]
    pub(crate) created_at: Location,
}

/// The error returned by [`Hooks::install`] if hooks are already installed.
///
/// It contains the hooks that were not installed. Pass them to [`Hooks::replace`]
/// to install them anyway.
///
/// # Examples
///
/// ```
/// use rootcause::hooks::{Hooks, HooksAlreadyInstalledError};
///
/// Hooks::new().install().expect("hooks are already installed");
///
/// let error: HooksAlreadyInstalledError = Hooks::new().install().unwrap_err();
/// assert_eq!(error.to_string(), "hooks are already installed globally");
/// let hooks: Hooks = error.0;
/// ```
pub struct HooksAlreadyInstalledError(pub Hooks);

impl core::fmt::Debug for HooksAlreadyInstalledError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("HooksAlreadyInstalledError").finish()
    }
}

impl core::fmt::Display for HooksAlreadyInstalledError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "hooks are already installed globally")
    }
}

impl core::error::Error for HooksAlreadyInstalledError {}

impl Hooks {
    /// Creates a set of hooks that adds the source location to each report.
    ///
    /// Without more hooks, reports are created and formatted in the same way as
    /// if no hooks were installed. Use
    /// [`new_without_locations`](Self::new_without_locations) to leave out the
    /// locations.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    pub fn new() -> Self {
        Self(Box::new(HookData {
            report_creation: vec![attachment_hook_to_stored_hook::<_, LocationHandler, _>(
                LocationHook,
            )],
            attachment_formatters: Default::default(),
            context_formatters: Default::default(),
            report_formatter: None,
            created_at: Location::caller(),
        }))
    }

    /// Creates an empty set of hooks, which does not add source locations.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{hooks::Hooks, prelude::*};
    ///
    /// Hooks::new_without_locations()
    ///     .install()
    ///     .expect("hooks are already installed");
    ///
    /// let report: Report = report!("Payment was declined");
    /// assert!(report.attachments().is_empty());
    /// ```
    #[track_caller]
    pub fn new_without_locations() -> Self {
        Self(Box::new(HookData {
            report_creation: Vec::new(),
            attachment_formatters: Default::default(),
            context_formatters: Default::default(),
            report_formatter: None,
            created_at: Location::caller(),
        }))
    }

    /// Adds an attachment to every new report.
    ///
    /// The collector can be a closure that returns a value which implements
    /// [`Display`](core::fmt::Display) and [`Debug`](core::fmt::Debug). It has no
    /// arguments, so it has to read a value such as a request ID from a global, a
    /// thread-local or a task-local variable.
    ///
    /// To format the value with another handler, implement
    /// [`AttachmentCollector`]. To choose the attachments based on the report,
    /// use [`report_creation_hook`](Self::report_creation_hook).
    ///
    /// # Examples
    ///
    /// ```
    /// use std::cell::Cell;
    ///
    /// use rootcause::{hooks::Hooks, prelude::*};
    ///
    /// thread_local! {
    ///     static REQUEST_ID: Cell<u64> = const { Cell::new(0) };
    /// }
    ///
    /// Hooks::new()
    ///     .attachment_collector(|| format!("request ID: {}", REQUEST_ID.get()))
    ///     .install()
    ///     .expect("hooks are already installed");
    ///
    /// // The closure runs when the report is created
    /// REQUEST_ID.set(17);
    /// let report: Report = report!("Disk is full");
    /// REQUEST_ID.set(18);
    /// assert!(report.to_string().contains("request ID: 17"));
    /// ```
    pub fn attachment_collector<A, C>(mut self, collector: C) -> Self
    where
        A: 'static + Send + Sync,
        C: AttachmentCollector<A> + Send + Sync + 'static,
    {
        self.0
            .report_creation
            .push(attachment_hook_to_stored_hook::<A, C::Handler, C>(
                collector,
            ));
        self
    }

    /// Adds a hook that can inspect and modify every new report.
    ///
    /// See [`ReportCreationHook`] for an example. If you want to add the same
    /// attachment to every report,
    /// [`attachment_collector`](Self::attachment_collector) is simpler.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn report_creation_hook<H>(mut self, hook: H) -> Self
    where
        H: ReportCreationHook + Send + Sync + 'static,
    {
        self.0
            .report_creation
            .push(creation_hook_to_stored_hook(hook));
        self
    }

    /// Sets how attachments of type `A` are formatted.
    ///
    /// Each type has at most one formatter, so this replaces an earlier
    /// formatter for `A`. See [`AttachmentFormatterHook`] for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn attachment_formatter<A, H>(mut self, hook: H) -> Self
    where
        A: Sized + 'static,
        H: AttachmentFormatterHook<A>,
    {
        self.0.attachment_formatters.insert::<A, H>(hook);
        self
    }

    /// Sets how contexts of type `C` are formatted.
    ///
    /// Each type has at most one formatter, so this replaces an earlier
    /// formatter for `C`. See [`ContextFormatterHook`] for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn context_formatter<C, H>(mut self, hook: H) -> Self
    where
        C: Sized + 'static,
        H: ContextFormatterHook<C>,
    {
        self.0.context_formatters.insert::<C, H>(hook);
        self
    }

    /// Sets the formatter that decides the layout of all reports.
    ///
    /// There is only one report formatter, so this replaces an earlier one. The
    /// default is [`DefaultReportFormatter::UNICODE`]. See [`report_formatter`]
    /// for the other styles, and for how to write your own.
    ///
    /// [`DefaultReportFormatter::UNICODE`]: builtin_hooks::report_formatter::DefaultReportFormatter::UNICODE
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn report_formatter<H>(mut self, hook: H) -> Self
    where
        H: ReportFormatter + 'static,
    {
        self.0.report_formatter = Some(Box::new(hook));
        self
    }

    /// Installs the hooks globally.
    ///
    /// The hooks normally stay in memory until the program exits.
    ///
    /// # Errors
    ///
    /// Returns [`HooksAlreadyInstalledError`] if hooks are already installed.
    /// The installed hooks are not changed. Use [`replace`](Self::replace) to
    /// replace them.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::hooks::Hooks;
    ///
    /// assert!(Hooks::new().install().is_ok());
    /// assert!(Hooks::new().install().is_err());
    /// ```
    pub fn install(self) -> Result<(), HooksAlreadyInstalledError> {
        let boxed = Box::into_raw(self.0);
        // SAFETY:
        //
        // 1. The pointer `boxed` is valid and was obtained from `Box::into_raw`.
        // 2. On success, the pointer will not be used anymore.
        // 3. On failure, the pointer remains owned by us and the install function will
        //    not create any additional references to it.
        let install_result = unsafe {
            // @add-unsafe-context: GlobalHooks
            // @add-unsafe-context: HooksHandle
            // @add-unsafe-context: Hooks
            // @add-unsafe-context: HookData
            // @add-unsafe-context: use_hooks
            // @add-unsafe-context: HOOKS
            HOOKS.install(boxed)
        };

        match install_result {
            Ok(()) => Ok(()),
            Err(()) => {
                // SAFETY:
                //
                // - This pointer was obtained from Box::into_raw above, so it is valid to
                //   convert it back into a Box.
                // - Since installation failed, we own the pointer and have the only reference
                //   to it.
                let hooks = unsafe { Box::from_raw(boxed) };

                Err(HooksAlreadyInstalledError(Hooks(hooks)))
            }
        }
    }

    /// Installs the hooks globally, and returns the hooks that were installed
    /// before.
    ///
    /// The previous hooks stay in memory, because another thread might still be
    /// using them. The returned [`HooksHandle`] can install them again.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{hooks::Hooks, prelude::*};
    ///
    /// Hooks::new().attachment_collector(|| "version: 1").replace();
    /// let previous = Hooks::new().attachment_collector(|| "version: 2").replace();
    /// assert!(previous.is_some());
    ///
    /// let report: Report = report!("Upload was interrupted");
    /// assert!(report.to_string().contains("version: 2"));
    /// # // Miri reports a memory leak if the previous hooks are not freed
    /// # // SAFETY: This program has only one thread, and it is not using the hooks
    /// # unsafe { previous.unwrap().reclaim() };
    /// ```
    pub fn replace(self) -> Option<HooksHandle> {
        self.leak().replace()
    }

    /// Leaks the hooks, returning a [`HooksHandle`] handle.
    ///
    /// This is useful for installing the hooks later using
    /// [`HooksHandle::replace`].
    fn leak(self) -> HooksHandle {
        let ptr = Box::into_raw(self.0);
        let ptr = NonNull::new(ptr).expect("Box::into_raw returned null pointer");
        HooksHandle { hook_data: ptr }
    }
}

/// Hooks that were installed earlier, returned by [`Hooks::replace`].
///
/// Dropping the handle is safe, but the hooks are never freed. This normally
/// does not matter, because most programs only install hooks once. Avoid
/// replacing hooks repeatedly in a long-running program, because each
/// replacement leaks the previous hooks. Use [`replace`](Self::replace) to
/// install the hooks again.
///
/// # Examples
///
/// Replacing the hooks temporarily:
///
/// ```
/// use rootcause::{
///     hooks::{Hooks, HooksHandle, builtin_hooks::report_formatter::DefaultReportFormatter},
///     prelude::*,
/// };
///
/// let report: Report = report!("Cache is corrupt");
/// Hooks::new().install().expect("hooks are already installed");
///
/// let original: HooksHandle = Hooks::new()
///     .report_formatter(DefaultReportFormatter::ASCII)
///     .replace()
///     .expect("hooks were installed above");
/// assert!(report.to_string().contains("o  Cache is corrupt"));
///
/// let ascii: Option<HooksHandle> = original.replace();
/// assert!(report.to_string().contains("● Cache is corrupt"));
/// # // Miri reports a memory leak if the replaced hooks are not freed
/// # // SAFETY: This program has only one thread, and it is not using the hooks
/// # unsafe { ascii.unwrap().reclaim() };
/// ```
#[derive(Debug)]
#[allow(
    missing_copy_implementations,
    reason = "ownership semantics require move-only"
)]
pub struct HooksHandle {
    /// # Safety
    ///
    /// 1. This pointer points to a valid HookData that has been created by
    ///    calling `Box::into_raw` on a `Box<HookData>`.
    /// 2. This struct has exclusive ownership of the pointer. No other
    ///    `HooksHandle` instances exist pointing to the same data.
    /// 3. There might exist shared references to the HookData created by
    ///    `use_hooks`. These references are always temporary (scoped to the
    ///    `use_hooks` call) and read-only. Deallocation through `reclaim()` is
    ///    only safe when the caller can guarantee no such references exist or
    ///    will be created in the future.
    /// 4. No mutation or deallocation of the pointed-to data will occur until
    ///    `reclaim()` is called.
    hook_data: NonNull<HookData>,
}

impl HooksHandle {
    /// Installs these hooks again, and returns the hooks that were installed
    /// before.
    ///
    /// See [`HooksHandle`] for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn replace(self) -> Option<HooksHandle> {
        let Self { hook_data } = self;

        // SAFETY:
        // 1. The `hook_data` pointer is valid and points to a `Box<HookData>` that has
        //    been turned into a raw pointer using `Box::into_raw` as guaranteed by the
        //    struct invariant.
        // 2. The `self` we have just deconstructed had ownership of the `new` pointer,
        //    which we now transfer to the called function.
        // 3. If the function returns `Some(ptr)`, then that pointer will have been
        //    created using `Box::into_raw`, and ownership of it is transferred to us.
        // 4. The returned pointer might still be referenced by this or other threads in
        //    the process of executing `use_hooks`, so it must not be deallocated or
        //    mutated until it is certain that all such function calls have completed.
        //    The struct invariant ensures we will not attempt to do so - the only way
        //    to deallocate is through `reclaim()`, which requires the caller to uphold
        //    the safety contract that no concurrent `use_hooks` calls exist. The
        //    returned `HooksHandle` can be safely stored because it provides exclusive
        //    ownership without allowing mutation until `reclaim()` is called.
        let hook_data = unsafe {
            // @add-unsafe-context: GlobalHooks
            // @add-unsafe-context: HooksHandle
            // @add-unsafe-context: Hooks
            // @add-unsafe-context: HookData
            // @add-unsafe-context: use_hooks
            // @add-unsafe-context: HOOKS
            HOOKS.replace(hook_data)
        };

        let hook_data = hook_data?;
        Some(Self { hook_data })
    }

    /// Takes back ownership of the hooks, so that they can be freed.
    ///
    /// It is very hard to know that this is safe in a program with more than
    /// one thread. Most programs should drop the handle instead.
    ///
    /// # Safety
    ///
    /// The caller must ensure that no thread, including the current one, is
    /// still using these hooks. Hooks are used while a report is created, and
    /// while a report, a context or an attachment is formatted or asked for its
    /// preferred formatting style. A call that started before the hooks were
    /// replaced can still be using them. In particular, do not call this from
    /// inside a hook.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::hooks::Hooks;
    ///
    /// Hooks::new().replace();
    /// let previous = Hooks::new().replace().expect("hooks were installed above");
    ///
    /// // SAFETY: This program has only one thread, and it is not creating or
    /// // formatting a report.
    /// let hooks: Hooks = unsafe { previous.reclaim() };
    /// ```
    pub unsafe fn reclaim(self) -> Hooks {
        // SAFETY:
        // - We know that the pointer is valid and was obtained from `Box::into_raw`
        //   because of the struct invariant.
        // - We know that we have exclusive ownership of the pointer because of the
        //   struct invariant.
        // - The caller has guaranteed that all calls to `use_hooks` that might have
        //   used this pointer have completed. Since this is the only way to access the
        //   pointer, we can safely convert it back into a Box here.
        let boxed = unsafe {
            // @add-unsafe-context: GlobalHooks
            // @add-unsafe-context: HooksHandle
            // @add-unsafe-context: Hooks
            // @add-unsafe-context: HookData
            // @add-unsafe-context: use_hooks
            // @add-unsafe-context: HOOKS
            Box::from_raw(self.hook_data.as_ptr())
        };
        Hooks(boxed)
    }
}

struct GlobalHooks {
    /// # Safety
    ///
    /// 1. This pointer will either be null, or point to a valid HookData that
    ///    has been created using `Box::into_raw`.
    /// 2. If the pointer is non-null, then it is owned by this struct.
    /// 3. All writing to the `AtomicPtr` is done using release semantics.
    /// 4. All reading from the `AtomicPtr` is done using acquire semantics when
    ///    the pointer will be dereferenced and with relaxed semantics
    ///    otherwise.
    /// 5. If the pointer is replaced, then the previous pointer might still be
    ///    referenced by this or other threads in the process of executing
    ///    `use_hooks`, so it must not be deallocated or mutated until it is
    ///    certain that all such function calls have completed.
    ptr: AtomicPtr<HookData>,
}

impl GlobalHooks {
    const fn new() -> Self {
        Self {
            ptr: AtomicPtr::new(core::ptr::null_mut()),
        }
    }

    /// Installs new hooks, returning an error if hooks are already installed.
    ///
    /// # Safety
    ///
    /// 1. The `new` pointer is valid and points to a `Box<HookData>` that has
    ///    been turned into a raw pointer using `Box::into_raw`.
    /// 2. On success the function claims ownership of the `new` pointer, and it
    ///    cannot be used by the caller anymore.
    /// 3. On failure, the `new` pointer remains owned by the caller, and no
    ///    additional references to it are created by this function.
    unsafe fn install(&self, new: *mut HookData) -> Result<(), ()> {
        // Use Release on success to synchronize with Acquire loads in `use_hooks`.
        // Use Relaxed on failure since we don't need synchronization when the
        // operation fails - the caller retains ownership and no sharing occurs.
        match self.ptr.compare_exchange(
            core::ptr::null_mut(),
            new,
            Ordering::Release,
            Ordering::Relaxed,
        ) {
            Ok(_) => Ok(()),
            Err(_) => Err(()),
        }
    }

    /// Replaces the currently installed hooks with `new`.
    ///
    /// # Safety
    ///
    /// 1. The `new` pointer is valid and points to a `Box<HookData>` that has
    ///    been turned into a raw pointer using `Box::into_raw`.
    /// 2. The function claims ownership of the `new` pointer.
    /// 3. If the function returns `Some(ptr)`, then ownership of that pointer
    ///    is transferred to the caller. The returned pointer is similarly
    ///    guaranteed to have been created using `Box::into_raw`.
    /// 4. The returned pointer might still be referenced by this or other
    ///    threads in the process of executing `use_hooks`, so it must not be
    ///    deallocated or mutated until it is certain that all such function
    ///    calls have completed.
    unsafe fn replace(&self, new: NonNull<HookData>) -> Option<NonNull<HookData>> {
        // Use AcqRel: Release ensures the new HookData is visible to future Acquire
        // loads in `use_hooks`; Acquire ensures we properly observe any previous
        // HookData before returning it (though we don't actually access it here).
        let previous = self.ptr.swap(new.as_ptr(), Ordering::AcqRel);
        NonNull::new(previous)
    }
}

static HOOKS: GlobalHooks = GlobalHooks::new();

/// A trait for calling hook functions with optional `HookData`.
///
/// This is functionally similar to `FnOnce(Option<&HookData>) -> R`, but
/// adds a `#[track_caller]` to allow `report_creation` hooks to track the
/// caller location.
pub(crate) trait HookCallback<R> {
    #[track_caller]
    fn call(self, hook_data: Option<&HookData>) -> R;
}

impl<R, F> HookCallback<R> for F
where
    for<'a> F: FnOnce(Option<&'a HookData>) -> R,
{
    fn call(self, hook_data: Option<&HookData>) -> R {
        self(hook_data)
    }
}

#[track_caller]
pub(crate) fn use_hooks<F, R>(f: F) -> R
where
    F: HookCallback<R>,
{
    let ptr = HOOKS.ptr.load(Ordering::Acquire);

    // SAFETY:
    // 1. The pointer was obtained from `Box::into_raw`, so it is either null or
    //    points to a valid `HookData`.
    // 2. The Acquire load synchronizes with the Release store in `install` and the
    //    AcqRel swap in `replace`, ensuring we see a properly initialized
    //    `HookData`.
    // 3. Even if the pointer is replaced by another thread immediately after we
    //    load it, the old `HookData` remains valid and will not be deallocated. The
    //    only way to deallocate is through `HooksHandle::reclaim()`, which is
    //    `unsafe` and requires the caller to guarantee that all `use_hooks` calls
    //    have completed.
    // 4. We only create a shared reference with a lifetime limited to this
    //    function. We do not mutate or deallocate the data, satisfying GlobalHooks
    //    invariant #5.
    let ptr = unsafe {
        // @add-unsafe-context: GlobalHooks
        // @add-unsafe-context: HooksHandle
        // @add-unsafe-context: Hooks
        // @add-unsafe-context: HookData
        // @add-unsafe-context: use_hooks
        // @add-unsafe-context: HOOKS
        ptr.as_ref()
    };

    f.call(ptr)
}
