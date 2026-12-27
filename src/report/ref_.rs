use alloc::vec;
use core::any::{Any, TypeId};

use rootcause_internals::handlers::{ContextFormattingStyle, FormattingFunction};

use crate::{
    Report, ReportIter,
    markers::{Cloneable, Dynamic, Local, SendSync, Uncloneable},
    report_attachments::ReportAttachments,
    report_collection::ReportCollection,
    util::{ErrorNoSourceWrapper, format_helper},
};

/// FIXME: Once rust-lang/rust#132922 gets resolved, we can make the `raw` field
/// an unsafe field and remove this module.
mod limit_field_access {
    use core::marker::PhantomData;

    use rootcause_internals::{RawReport, RawReportRef};

    use crate::markers::{Cloneable, Dynamic, SendSync};

    /// A reference to a [`Report`].
    ///
    /// It is created with [`Report::as_ref`], or from the children of a report. It
    /// implements `Copy`, and most of its methods return references with the
    /// full lifetime `'a`.
    ///
    /// The ownership is either [`Cloneable`] or [`Uncloneable`]. With a
    /// [`Cloneable`] reference, you can use [`clone_arc`] to get a [`Report`]
    /// that shares its data with the original one. References to a [`Mutable`]
    /// report are [`Uncloneable`], because such a report has a single owner.
    /// The children of a report are always [`Cloneable`].
    ///
    /// # Examples
    ///
    /// Finding the original cause of a report:
    ///
    /// ```
    /// use rootcause::{ReportRef, markers::{Dynamic, Uncloneable}, prelude::*};
    ///
    /// fn root_cause(report: ReportRef<'_, Dynamic, Uncloneable>) -> String {
    ///     match report.children().get(0) {
    ///         Some(child) => root_cause(child.into_uncloneable()),
    ///         None => report.format_current_context().to_string(),
    ///     }
    /// }
    ///
    /// let report: Report<&str> = report!("Connection refused").context("Failed to load user");
    /// assert_eq!(root_cause(report.as_ref().into_dynamic()), "Connection refused");
    /// ```
    ///
    /// [`Report`]: crate::Report
    /// [`Report::as_ref`]: crate::Report::as_ref
    /// [`Cloneable`]: crate::markers::Cloneable
    /// [`Uncloneable`]: crate::markers::Uncloneable
    /// [`Mutable`]: crate::markers::Mutable
    /// [`clone_arc`]: ReportRef::clone_arc
    // # Safety invariants
    //
    // This reference behaves like a `&'a Report<C, O, T>` for some unknown
    // `C` and `O`, and upholds the usual safety invariants of shared references:
    //
    // 1. The pointee is properly initialized for the entire lifetime `'a`.
    // 2. The pointee is not mutated for the entire lifetime `'a`.
    #[repr(transparent)]
    pub struct ReportRef<
        'a,
        Context: ?Sized + 'static = Dynamic,
        Ownership: 'static = Cloneable,
        ThreadSafety: 'static = SendSync,
    > {
        /// # Safety
        ///
        /// The following safety invariants are guaranteed to be upheld as long
        /// as this struct exists:
        ///
        /// 1. `C` must either be a type bounded by `Sized + 'static`, or
        ///    `Dynamic`.
        /// 2. `O` must either be `Cloneable` or `Uncloneable`.
        /// 3. `T` must either be `SendSync` or `Local`.
        /// 4. If `C` is a `Sized` type: The context embedded in the report must
        ///    be of type `C`
        /// 5. If `O = Cloneable`: All other references to this report are
        ///    compatible with shared ownership. Specifically there are no
        ///    references with an assumption that the strong_count is `1`.
        /// 6. All references to any sub-reports of this report are compatible
        ///    with shared ownership. Specifically there are no references with
        ///    an assumption that the strong_count is `1`.
        /// 7. If `T = SendSync`: All contexts and attachments in the report and
        ///    all sub-reports must be `Send+Sync`
        ///
        /// [`RawReport`]: rootcause_internals::RawReport
        /// [`Mutable`]: crate::markers::Mutable
        raw: RawReportRef<'a>,
        _context: PhantomData<fn(Context) -> Context>,
        _ownership: PhantomData<Ownership>,
        _thread_safety: PhantomData<ThreadSafety>,
    }

    impl<'a, C: ?Sized, O, T> ReportRef<'a, C, O, T> {
        /// Creates a new Report from a raw report
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. `C` must either be a type bounded by `Sized`, or `Dynamic`.
        /// 2. `O` must either be `Cloneable` or `Uncloneable`.
        /// 3. `T` must either be `SendSync` or `Local`.
        /// 4. If `C` is a `Sized` type: The context embedded in the report must
        ///    be of type `C`
        /// 5. If `O = Cloneable`: All other references to this report are
        ///    compatible with shared ownership. Specifically there are no
        ///    references with an assumption that the strong_count is `1`.
        /// 6. All references to any sub-reports of this report are compatible
        ///    with shared ownership. Specifically there are no references with
        ///    an assumption that the strong_count is `1`.
        /// 7. If `T = SendSync`: All contexts and attachments in the report and
        ///    all sub-reports must be `Send+Sync`
        ///
        /// [`Report`]: crate::Report
        /// [`RawReport`]: rootcause_internals::RawReport
        /// [`ReportMut`]: crate::ReportMut
        /// [`Mutable`]: crate::markers::Mutable
        #[must_use]
        pub(crate) unsafe fn from_raw(raw: RawReportRef<'a>) -> Self {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Guaranteed by our caller
            // 2. Guaranteed by our caller
            // 3. Guaranteed by our caller
            // 4. Guaranteed by our caller
            // 5. Guaranteed by our caller
            // 6. Guaranteed by our caller
            // 7. Guaranteed by our caller
            Self {
                raw,
                _context: PhantomData,
                _ownership: PhantomData,
                _thread_safety: PhantomData,
            }
        }

        /// Creates a slice of [`ReportRef`] from a slice of [`RawReport`].
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. `C` must either be a type bounded by `Sized`, or `Dynamic`.
        /// 2. `O` must either be `Cloneable` or `Uncloneable`.
        /// 3. `T` must either be `SendSync` or `Local`.
        /// 4. If `C` is a `Sized` type: The contexts embedded in all of the
        ///    [`RawReport`]s in the slice are of type `C`
        /// 5. If `O = Cloneable`: All other references to these reports are
        ///    compatible with shared ownership. Specifically there are no
        ///    references with an assumption that the strong_count is `1`.
        /// 6. All references to any sub-reports of these reports are compatible
        ///    with shared ownership. Specifically there are no references with
        ///    an assumption that the strong_count is `1`.
        /// 7. If `T = SendSync`: All contexts and attachments in these reports
        ///    and all sub-reports must be `Send+Sync`
        pub(crate) unsafe fn from_raw_slice(raw: &'a [RawReport]) -> &'a [ReportRef<'a, C, O, T>] {
            let len = raw.len();
            let raw_ptr: *const RawReport = raw.as_ptr();

            // SAFETY: We must uphold the safety invariants of the raw field for
            // all reports in the slice:
            // 1. Guaranteed by our caller
            // 2. Guaranteed by our caller
            // 3. Guaranteed by our caller
            // 4. Guaranteed by our caller
            // 5. Guaranteed by our caller
            // 6. Guaranteed by our caller
            // 7. Guaranteed by our caller
            let report_ref_ptr = raw_ptr.cast::<ReportRef<'a, C, O, T>>();

            // SAFETY:
            // 1. The pointer is valid and properly aligned because it points to the first
            //    element of a valid slice of `RawReport`s
            // 2. The length is correct because we obtained it from the original slice of
            //    `RawReport`s
            // 3. Each `ReportRef` is `repr(transparent)` over `RawReportRef`, which is
            //    repr(transparent) over the same underlying pointer as `RawReport`, so the
            //    alignment and validity are preserved
            // 4. We are not creating mutable references, so there are no aliasing issues to
            //    consider
            // 5. The safety invariants for each `ReportRef` are upheld as guaranteed by our
            //    caller
            unsafe {
                // @add-unsafe-context: RawReport
                // @add-unsafe-context: RawReportRef
                core::slice::from_raw_parts(report_ref_ptr, len)
            }
        }

        /// Returns the underlying raw report reference.
        #[must_use]
        pub(crate) fn as_raw_ref(self) -> RawReportRef<'a> {
            // SAFETY: We are destroying `self`, so we no longer
            // need to uphold any safety invariants.
            self.raw
        }
    }

    // SAFETY: We must uphold the safety invariants of the raw field for both the
    // original and the copy:
    // 1. This remains true for both the original and the copy
    // 2. This remains true for both the original and the copy
    // 3. This remains true for both the original and the copy
    // 4. This remains true for both the original and the copy
    // 5. This remains true for both the original and the copy
    // 6. This remains true for both the original and the copy
    // 7. This remains true for both the original and the copy
    impl<'a, C: ?Sized, O, T> Copy for ReportRef<'a, C, O, T> {}

    // SAFETY: The [`Report`] we are referencing is [`Sync`], thus by definition the reference itself is [`Send`]
    unsafe impl<'a, C: ?Sized, O> Send for ReportRef<'a, C, O, SendSync> {}

    // SAFETY: The [`Report`] we are referencing is [`Sync`] and [`ReportRef`] is [`Send`] then [`&ReportRef`] is also [`Send`],
    // which is the same as saying [`ReportRef`] is [`Sync`].
    unsafe impl<'a, C: ?Sized, O> Sync for ReportRef<'a, C, O, SendSync> {}
}
pub use limit_field_access::ReportRef;

impl<'a, C: ?Sized, O, T> Clone for ReportRef<'a, C, O, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<'a, C: Sized, O, T> ReportRef<'a, C, O, T> {
    /// Returns a reference to the context.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn current_context(self) -> &'a C {
        let raw = self.as_raw_ref();

        // SAFETY:
        // 1. Guaranteed by the invariants of this type.
        unsafe { raw.context_downcast_unchecked() }
    }
}

impl<'a, C: ?Sized, O, T> ReportRef<'a, C, O, T> {
    /// Maps a Cloneable report reference to a report reference with any
    /// ownership
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. `O` must either be `Cloneable` or `Uncloneable`.
    pub(crate) unsafe fn from_cloneable(
        report: ReportRef<'a, C, Cloneable, T>,
    ) -> ReportRef<'a, C, O, T> {
        let raw = report.as_raw_ref();

        // SAFETY:
        // 1. This is guaranteed by the safety invariants of the argument
        // 2. This is guaranteed by the caller
        // 3. This is guaranteed by the safety invariants of the argument
        // 4. This is guaranteed by the safety invariants of the argument
        // 5. If `O = Cloneable`: This is guaranteed by the safety invariants of the
        //    argument. If `O = Uncloneable`: This is trivially true. The caller
        //    guarantees that these are the only possibilities.
        // 6. This is guaranteed by the safety invariants of the argument
        // 7. This is guaranteed by the safety invariants of the argument
        unsafe { ReportRef::<'a, C, O, T>::from_raw(raw) }
    }

    /// Returns the children.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn children(self) -> &'a ReportCollection<Dynamic, T> {
        let raw = self.as_raw_ref().children();

        // SAFETY:
        // 1. This is guaranteed by our safety invariants.
        // 2. The invariants of this type guarantee that `T` is either `SendSync` or
        //    `Local`.
        // 3. `C=Dynamic`, so this is trivially true.
        // 4. This is guaranteed by our safety invariants.
        // 5. This is guaranteed by our safety invariants.
        unsafe {
            // @add-unsafe-context: Dynamic
            ReportCollection::<Dynamic, T>::from_raw_ref(raw)
        }
    }

    /// Returns the attachments.
    ///
    /// See [`Report::attachments`](crate::Report::attachments) for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn attachments(self) -> &'a ReportAttachments<T> {
        let raw = self.as_raw_ref().attachments();

        // SAFETY:
        // 1. `T` is guaranteed to either be `Local` or `SendSync` by the invariants of
        //    this type.
        // 2. This is guaranteed by our own safety invariants.
        unsafe { ReportAttachments::<T>::from_raw_ref(raw) }
    }

    /// Converts the context type to [`Dynamic`].
    ///
    /// Use [`ReportRef::downcast_report`] to convert the reference back.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn into_dynamic(self) -> ReportRef<'a, Dynamic, O, T> {
        let raw = self.as_raw_ref();

        // SAFETY:
        // 1. `C=Dynamic`, so this is trivially true.
        // 2. This is guaranteed by our own safety invariants.
        // 3. This is guaranteed by our own safety invariants.
        // 4. `C=Dynamic`, so this is trivially true.
        // 5. This is guaranteed by our own safety invariants.
        // 6. This is guaranteed by our own safety invariants.
        // 7. This is guaranteed by our own safety invariants.
        unsafe {
            // @add-unsafe-context: Dynamic
            ReportRef::<Dynamic, O, T>::from_raw(raw)
        }
    }

    /// Converts the ownership to [`Uncloneable`].
    ///
    /// See [`ReportRef`] for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn into_uncloneable(self) -> ReportRef<'a, C, Uncloneable, T> {
        let raw = self.as_raw_ref();

        // SAFETY:
        // 1. This is guaranteed by our own safety invariants.
        // 2. `O=Uncloneable`, so this is trivially true.
        // 3. This is guaranteed by our own safety invariants.
        // 4. This is guaranteed by our own safety invariants.
        // 5. `O=Uncloneable`, so this is trivially true.
        // 6. This is guaranteed by our own safety invariants.
        // 7. This is guaranteed by our own safety invariants.
        unsafe { ReportRef::<C, Uncloneable, T>::from_raw(raw) }
    }

    /// Converts the thread safety to [`Local`].
    ///
    /// The reference can no longer be sent to another thread.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn into_local(self) -> ReportRef<'a, C, O, Local> {
        let raw = self.as_raw_ref();

        // SAFETY:
        // 1. This is guaranteed by our own safety invariants.
        // 2. This is guaranteed by our own safety invariants.
        // 3. `T=Local`, so this is trivially true.
        // 4. This is guaranteed by our own safety invariants.
        // 5. This is guaranteed by our own safety invariants.
        // 6. This is guaranteed by our own safety invariants.
        // 7. `T=Local`, so this is trivially true.
        unsafe { ReportRef::<C, O, Local>::from_raw(raw) }
    }

    /// Iterates over this report and all of its descendants.
    ///
    /// See [`ReportIter`] for the order. The returned references have the same
    /// ownership as this one. Use [`ReportRef::iter_sub_reports`] if you need
    /// [`Cloneable`] references. See
    /// [`Report::iter_reports`](crate::Report::iter_reports) for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn iter_reports(self) -> ReportIter<'a, O, T> {
        let stack = vec![self.into_dynamic()];
        ReportIter::from_raw(stack)
    }

    /// Iterates over all descendants of this report.
    ///
    /// See [`ReportIter`] for the order. The returned references are always
    /// [`Cloneable`]. See
    /// [`Report::iter_sub_reports`](crate::Report::iter_sub_reports) for an
    /// example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn iter_sub_reports(self) -> ReportIter<'a, Cloneable, T> {
        let stack = self.children().iter().rev().collect();
        ReportIter::from_raw(stack)
    }

    /// Returns the [`TypeId`] of the context.
    ///
    /// See
    /// [`Report::current_context_type_id`](crate::Report::current_context_type_id)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn current_context_type_id(self) -> TypeId {
        self.as_raw_ref().context_type_id()
    }

    /// Returns the name of the type of the context, as returned by
    /// [`core::any::type_name`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn current_context_type_name(self) -> &'static str {
        self.as_raw_ref().context_type_name()
    }

    /// Returns the context as a [`&dyn Any`](Any).
    ///
    /// See
    /// [`Report::current_context_as_any`](crate::Report::current_context_as_any)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn current_context_as_any(self) -> &'a (dyn Any + 'static) {
        self.as_raw_ref().context_as_any()
    }

    /// Returns the [`TypeId`] of the [handler](crate::handlers) that formats
    /// the context.
    ///
    /// See
    /// [`Report::current_context_handler_type_id`](crate::Report::current_context_handler_type_id)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn current_context_handler_type_id(self) -> TypeId {
        self.as_raw_ref().context_handler_type_id()
    }

    /// Returns the [`source`](core::error::Error::source) of the context.
    ///
    /// See
    /// [`Report::current_context_error_source`](crate::Report::current_context_error_source)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn current_context_error_source(self) -> Option<&'a (dyn core::error::Error + 'static)> {
        self.as_raw_ref().context_source()
    }

    /// Formats only the context, without attachments and children.
    ///
    /// See
    /// [`Report::format_current_context`](crate::Report::format_current_context)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn format_current_context(self) -> impl core::fmt::Display + core::fmt::Debug {
        format_helper(
            self.into_dynamic().into_uncloneable().into_local(),
            |report, formatter| crate::hooks::context_formatter::display_context(report, formatter),
            |report, formatter| crate::hooks::context_formatter::debug_context(report, formatter),
        )
    }

    /// Like [`ReportRef::format_current_context`], but ignores the installed
    /// [context formatters](crate::hooks::context_formatter) and always uses
    /// the [handler](crate::handlers) of the context.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn format_current_context_unhooked(self) -> impl core::fmt::Display + core::fmt::Debug {
        format_helper(
            self.as_raw_ref(),
            |report, formatter| report.context_display(formatter),
            |report, formatter| report.context_debug(formatter),
        )
    }

    /// Formats the report with the given formatter, instead of the installed
    /// one.
    ///
    /// See [`Report::format_with`](crate::Report::format_with) for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn format_with<H: crate::hooks::report_formatter::ReportFormatter>(
        self,
        hook: &H,
    ) -> impl core::fmt::Display + core::fmt::Debug {
        let report = self.into_dynamic().into_uncloneable().into_local();
        format_helper(
            (report, hook),
            |(report, hook), formatter| {
                hook.format_report(report, formatter, FormattingFunction::Display)
            },
            |(report, hook), formatter| {
                hook.format_report(report, formatter, FormattingFunction::Debug)
            },
        )
    }

    /// Returns how the context should be formatted, when the report itself is
    /// formatted with the given function.
    ///
    /// See
    /// [`Report::preferred_context_formatting_style`](crate::Report::preferred_context_formatting_style)
    /// for more information.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn preferred_context_formatting_style(
        self,
        report_formatting_function: FormattingFunction,
    ) -> ContextFormattingStyle {
        crate::hooks::context_formatter::get_preferred_context_formatting_style(
            self.into_dynamic().into_uncloneable().into_local(),
            report_formatting_function,
        )
    }

    /// Like [`ReportRef::preferred_context_formatting_style`], but ignores the
    /// installed [context formatters](crate::hooks::context_formatter) and
    /// always uses the [handler](crate::handlers) of the context.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn preferred_context_formatting_style_unhooked(
        self,
        report_formatting_function: FormattingFunction,
    ) -> ContextFormattingStyle {
        self.as_raw_ref()
            .preferred_context_formatting_style(report_formatting_function)
    }

    /// Returns the number of owned [`Report`](crate::Report)s that share this
    /// allocation.
    ///
    /// See [`Report::strong_count`](crate::Report::strong_count) for an
    /// example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn strong_count(self) -> usize {
        self.as_raw_ref().strong_count()
    }
}

impl<'a, O, T> ReportRef<'a, Dynamic, O, T> {
    /// Returns a reference to the context if it is of type `C`.
    ///
    /// See
    /// [`Report::downcast_current_context`](crate::Report::downcast_current_context)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn downcast_current_context<C>(self) -> Option<&'a C>
    where
        C: Sized + 'static,
    {
        let report = self.downcast_report()?;
        Some(report.current_context())
    }

    /// Like [`ReportRef::downcast_current_context`], but does not check the
    /// type.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The current context is of type `C`. You can check this with
    ///    [`ReportRef::current_context_type_id`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub unsafe fn downcast_current_context_unchecked<C>(self) -> &'a C
    where
        C: Sized + 'static,
    {
        let raw = self.as_raw_ref();

        // SAFETY:
        // 1. This is guaranteed by the caller.
        unsafe {
            // @add-unsafe-context: markers::ObjectMarker
            raw.context_downcast_unchecked()
        }
    }

    /// Converts the context type from [`Dynamic`] to `C`, if the context is of
    /// that type.
    ///
    /// See [`Report::downcast_report`](crate::Report::downcast_report) for an
    /// example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn downcast_report<C>(self) -> Option<ReportRef<'a, C, O, T>>
    where
        C: Sized,
    {
        if TypeId::of::<C>() == self.current_context_type_id() {
            // SAFETY:
            // 1. We just verified that the type matches.
            let report = unsafe { self.downcast_report_unchecked() };

            Some(report)
        } else {
            None
        }
    }

    /// Like [`ReportRef::downcast_report`], but does not check the type.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The current context is of type `C`. You can check this with
    ///    [`ReportRef::current_context_type_id`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub unsafe fn downcast_report_unchecked<C>(self) -> ReportRef<'a, C, O, T>
    where
        C: Sized,
    {
        let raw = self.as_raw_ref();

        // SAFETY:
        // 1. `C` is bounded by `Sized` in the function signature.
        // 2. This is guaranteed by our own safety invariants.
        // 3. This is guaranteed by our own safety invariants.
        // 4. Guaranteed by the caller.
        // 5. Guaranteed by our own safety invariants.
        // 6. Guaranteed by our own safety invariants.
        // 7. Guaranteed by our own safety invariants.
        unsafe { ReportRef::<C, O, T>::from_raw(raw) }
    }
}

impl<'a, C: ?Sized, T> ReportRef<'a, C, Cloneable, T> {
    /// Returns a [`Report`] that shares its data with the original one.
    ///
    /// This only increments a reference count.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{ReportRef, markers::{Cloneable, Dynamic}, prelude::*};
    ///
    /// fn record(failures: &mut Vec<Report<Dynamic, Cloneable>>, report: ReportRef<'_>) {
    ///     failures.push(report.clone_arc());
    /// }
    ///
    /// let mut failures: Vec<Report<Dynamic, Cloneable>> = Vec::new();
    /// let report: Report<Dynamic, Cloneable> = report!("Backup failed").into_cloneable();
    /// record(&mut failures, report.as_ref());
    /// assert_eq!(report.strong_count(), 2);
    /// ```
    #[must_use]
    pub fn clone_arc(self) -> Report<C, Cloneable, T> {
        let raw = self.as_raw_ref();

        // SAFETY:
        // 1. Since `O=Cloneable`, this is guaranteed by our own safety invariants.
        let cloned_raw = unsafe { raw.clone_arc() };

        // SAFETY:
        // 1. Guaranteed by the invariants of this type.
        // 2. `O=Cloneable`, so this is trivially true.
        // 3. Guaranteed by the invariants of this type.
        // 4. This is guaranteed by our own safety invariants.
        // 5. `O=Cloneable`, so this is trivially true.
        // 6. This is guaranteed by our own safety invariants.
        // 7. This is guaranteed by our own safety invariants.
        // 8. This is guaranteed by our own safety invariants.
        unsafe { Report::<C, Cloneable, T>::from_raw(cloned_raw) }
    }
}

impl<'a, C: ?Sized, T> From<ReportRef<'a, C, Cloneable, T>> for Report<C, Cloneable, T> {
    fn from(report: ReportRef<'a, C, Cloneable, T>) -> Self {
        report.clone_arc()
    }
}

impl<'a, C: ?Sized, O, T> core::fmt::Display for ReportRef<'a, C, O, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let report = self.into_dynamic().into_uncloneable().into_local();
        crate::hooks::report_formatter::format_report(report, f, FormattingFunction::Display)
    }
}

impl<'a, C: ?Sized, O, T> core::fmt::Debug for ReportRef<'a, C, O, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let report = self.into_dynamic().into_uncloneable().into_local();
        crate::hooks::report_formatter::format_report(report, f, FormattingFunction::Debug)
    }
}

impl<'a, C: ?Sized, O> ReportRef<'a, C, O, SendSync> {
    /// Like [`Report::as_dyn_error`](crate::Report::as_dyn_error).
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn as_dyn_error(&self) -> &(dyn core::error::Error + Send + Sync + 'a) {
        ErrorNoSourceWrapper::new(self)
    }
}

impl<'a, C: ?Sized, O> ReportRef<'a, C, O, Local> {
    /// Like [`Report::as_dyn_error`](crate::Report::as_dyn_error), but the
    /// trait object is not `Send + Sync`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn as_dyn_error(&self) -> &(dyn core::error::Error + 'a) {
        ErrorNoSourceWrapper::new(self)
    }
}

impl<'a, C: ?Sized, O> AsRef<dyn core::error::Error + 'a> for ReportRef<'a, C, O, Local> {
    fn as_ref(&self) -> &(dyn core::error::Error + 'a) {
        ErrorNoSourceWrapper::new(self)
    }
}

impl<'a, C: ?Sized, O> AsRef<dyn core::error::Error + Send + Sync + 'a>
    for ReportRef<'a, C, O, SendSync>
{
    fn as_ref(&self) -> &(dyn core::error::Error + Send + Sync + 'a) {
        ErrorNoSourceWrapper::new(self)
    }
}

impl<'a, C: ?Sized, O, T> Unpin for ReportRef<'a, C, O, T> {}

macro_rules! from_impls {
    ($(
        <
            $($param:ident),*
        >:
        $context1:ty => $context2:ty,
        $ownership1:ty => $ownership2:ty,
        $thread_safety1:ty => $thread_safety2:ty,
        [$($op:ident),*]
    ),* $(,)?) => {
        $(
            impl<'a, $($param),*> From<ReportRef<'a, $context1, $ownership1, $thread_safety1>> for ReportRef<'a, $context2, $ownership2, $thread_safety2>
            {
                fn from(report: ReportRef<'a, $context1, $ownership1, $thread_safety1>) -> Self {
                    report
                        $(
                            .$op()
                        )*
                }
            }
        )*
    };
}

from_impls!(
    <C>: C => C, Cloneable => Cloneable, SendSync => Local, [into_local],
    <C>: C => C, Cloneable => Uncloneable, SendSync => SendSync, [into_uncloneable],
    <C>: C => C, Cloneable => Uncloneable, SendSync => Local, [into_uncloneable, into_local],
    <C>: C => C, Cloneable => Uncloneable, Local => Local, [into_uncloneable],
    <C>: C => C, Uncloneable => Uncloneable, SendSync => Local, [into_local],
    <C>: C => Dynamic, Cloneable => Cloneable, SendSync => SendSync, [into_dynamic],
    <C>: C => Dynamic, Cloneable => Cloneable, SendSync => Local, [into_dynamic, into_local],
    <C>: C => Dynamic, Cloneable => Cloneable, Local => Local, [into_dynamic],
    <C>: C => Dynamic, Cloneable => Uncloneable, SendSync => SendSync, [into_dynamic, into_uncloneable],
    <C>: C => Dynamic, Cloneable => Uncloneable, SendSync => Local, [into_dynamic, into_uncloneable, into_local],
    <C>: C => Dynamic, Cloneable => Uncloneable, Local => Local, [into_dynamic, into_uncloneable],
    <C>: C => Dynamic, Uncloneable => Uncloneable, SendSync => SendSync, [into_dynamic],
    <C>: C => Dynamic, Uncloneable => Uncloneable, SendSync => Local, [into_dynamic, into_local],
    <C>: C => Dynamic, Uncloneable => Uncloneable, Local => Local, [into_dynamic, into_uncloneable],
    <>:  Dynamic => Dynamic, Cloneable => Cloneable, SendSync => Local, [into_local],
    <>:  Dynamic => Dynamic, Cloneable => Uncloneable, SendSync => SendSync, [into_uncloneable],
    <>:  Dynamic => Dynamic, Cloneable => Uncloneable, SendSync => Local, [into_uncloneable, into_local],
    <>:  Dynamic => Dynamic, Cloneable => Uncloneable, Local => Local, [into_uncloneable],
    <>:  Dynamic => Dynamic, Uncloneable => Uncloneable, SendSync => Local, [into_local],
);

#[cfg(test)]
mod tests {
    use alloc::string::String;

    use super::*;
    use crate::markers::{Mutable, Uncloneable};

    #[allow(dead_code)]
    struct NonSend(*const ());
    static_assertions::assert_not_impl_any!(NonSend: Send, Sync);

    #[test]
    fn test_report_ref_send_sync() {
        static_assertions::assert_impl_any!(ReportRef<'static, (), Uncloneable, SendSync>: Send, Sync);
        static_assertions::assert_impl_any!(ReportRef<'static, (), Cloneable, SendSync>: Send, Sync);
        static_assertions::assert_impl_any!(ReportRef<'static, String, Uncloneable, SendSync>: Send, Sync);
        static_assertions::assert_impl_any!(ReportRef<'static, String, Cloneable, SendSync>: Send, Sync);
        static_assertions::assert_impl_any!(ReportRef<'static, NonSend, Uncloneable, SendSync>: Send, Sync);
        static_assertions::assert_impl_any!(ReportRef<'static, NonSend, Cloneable, SendSync>: Send, Sync);
        static_assertions::assert_impl_any!(ReportRef<'static, Dynamic, Uncloneable, SendSync>: Send, Sync);
        static_assertions::assert_impl_any!(ReportRef<'static, Dynamic, Cloneable, SendSync>: Send, Sync);

        static_assertions::assert_not_impl_any!(ReportRef<'static, (), Uncloneable, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportRef<'static, (), Cloneable, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportRef<'static, String, Uncloneable, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportRef<'static, String, Cloneable, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportRef<'static, NonSend, Uncloneable, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportRef<'static, NonSend, Cloneable, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportRef<'static, Dynamic, Uncloneable, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportRef<'static, Dynamic, Cloneable, Local>: Send, Sync);
    }

    #[test]
    fn test_report_ref_unpin() {
        static_assertions::assert_impl_all!(ReportRef<'static, (), Uncloneable, SendSync>: Unpin);
        static_assertions::assert_impl_all!(ReportRef<'static, (), Cloneable, SendSync>: Unpin);
        static_assertions::assert_impl_all!(ReportRef<'static, String, Uncloneable, SendSync>: Unpin);
        static_assertions::assert_impl_all!(ReportRef<'static, String, Cloneable, SendSync>: Unpin);
        static_assertions::assert_impl_all!(ReportRef<'static, NonSend, Uncloneable, SendSync>: Unpin);
        static_assertions::assert_impl_all!(ReportRef<'static, NonSend, Cloneable, SendSync>: Unpin);
        static_assertions::assert_impl_all!(ReportRef<'static, Dynamic, Uncloneable, SendSync>: Unpin);
        static_assertions::assert_impl_all!(ReportRef<'static, Dynamic, Cloneable, SendSync>: Unpin);

        static_assertions::assert_impl_all!(ReportRef<'static, (), Uncloneable, Local>: Unpin);
        static_assertions::assert_impl_all!(ReportRef<'static, (), Cloneable, Local>: Unpin);
        static_assertions::assert_impl_all!(ReportRef<'static, String, Uncloneable, Local>: Unpin);
        static_assertions::assert_impl_all!(ReportRef<'static, String, Cloneable, Local>: Unpin);
        static_assertions::assert_impl_all!(ReportRef<'static, NonSend, Uncloneable, Local>: Unpin);
        static_assertions::assert_impl_all!(ReportRef<'static, NonSend, Cloneable, Local>: Unpin);
        static_assertions::assert_impl_all!(ReportRef<'static, Dynamic, Uncloneable, Local>: Unpin);
        static_assertions::assert_impl_all!(ReportRef<'static, Dynamic, Cloneable, Local>: Unpin);
    }

    #[test]
    fn test_report_ref_copy_clone() {
        static_assertions::assert_impl_all!(ReportRef<'static, (), Uncloneable, SendSync>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportRef<'static, (), Cloneable, SendSync>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportRef<'static, (), Uncloneable, Local>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportRef<'static, (), Cloneable, Local>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportRef<'static, String, Uncloneable, SendSync>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportRef<'static, String, Cloneable, SendSync>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportRef<'static, String, Uncloneable, Local>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportRef<'static, String, Cloneable, Local>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportRef<'static, NonSend, Uncloneable, SendSync>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportRef<'static, NonSend, Cloneable, SendSync>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportRef<'static, NonSend, Uncloneable, Local>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportRef<'static, NonSend, Cloneable, Local>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportRef<'static, Dynamic, Uncloneable, SendSync>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportRef<'static, Dynamic, Cloneable, SendSync>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportRef<'static, Dynamic, Uncloneable, Local>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportRef<'static, Dynamic, Cloneable, Local>: Copy, Clone);
    }

    #[test]
    fn test_report_ref_into_report() {
        static_assertions::assert_impl_all!(Report<(), Cloneable, Local>: From<ReportRef<'static, (), Cloneable, Local>>);
        static_assertions::assert_impl_all!(Report<(), Cloneable, SendSync>: From<ReportRef<'static, (), Cloneable, SendSync>>);
        static_assertions::assert_impl_all!(Report<String, Cloneable, Local>: From<ReportRef<'static, String, Cloneable, Local>>);
        static_assertions::assert_impl_all!(Report<String, Cloneable, SendSync>: From<ReportRef<'static, String, Cloneable, SendSync>>);
        static_assertions::assert_impl_all!(Report<NonSend, Cloneable, Local>: From<ReportRef<'static, NonSend, Cloneable, Local>>);
        static_assertions::assert_impl_all!(Report<NonSend, Cloneable, SendSync>: From<ReportRef<'static, NonSend, Cloneable, SendSync>>);
        static_assertions::assert_impl_all!(Report<Dynamic, Cloneable, Local>: From<ReportRef<'static, Dynamic, Cloneable, Local>>);
        static_assertions::assert_impl_all!(Report<Dynamic, Cloneable, SendSync>: From<ReportRef<'static, Dynamic, Cloneable, SendSync>>);

        static_assertions::assert_not_impl_any!(Report<(), Mutable, Local>: From<ReportRef<'static, (), Uncloneable, Local>>);
        static_assertions::assert_not_impl_any!(Report<(), Mutable, SendSync>: From<ReportRef<'static, (), Uncloneable, SendSync>>);
        static_assertions::assert_not_impl_any!(Report<String, Mutable, Local>: From<ReportRef<'static, String, Uncloneable, Local>>);
        static_assertions::assert_not_impl_any!(Report<String, Mutable, SendSync>: From<ReportRef<'static, String, Uncloneable, SendSync>>);
        static_assertions::assert_not_impl_any!(Report<NonSend, Mutable, Local>: From<ReportRef<'static, NonSend, Uncloneable, Local>>);
        static_assertions::assert_not_impl_any!(Report<NonSend, Mutable, SendSync>: From<ReportRef<'static, NonSend, Uncloneable, SendSync>>);
        static_assertions::assert_not_impl_any!(Report<Dynamic, Mutable, Local>: From<ReportRef<'static, Dynamic, Uncloneable, Local>>);
        static_assertions::assert_not_impl_any!(Report<Dynamic, Mutable, SendSync>: From<ReportRef<'static, Dynamic, Uncloneable, SendSync>>);
    }
}
