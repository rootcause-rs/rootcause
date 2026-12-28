use alloc::vec::Vec;

use rootcause_internals::handlers::{ContextHandler, FormattingFunction};

use crate::{
    Report, ReportRef, handlers,
    markers::{self, Cloneable, Dynamic, Local, Mutable, SendSync, Uncloneable},
    report_attachments::ReportAttachments,
    report_collection::{ReportCollectionIntoIter, ReportCollectionIter},
};

/// FIXME: Once rust-lang/rust#132922 gets resolved, we can make the `raw` field
/// an unsafe field and remove this module.
mod limit_field_access {
    use alloc::vec::Vec;
    use core::marker::PhantomData;

    use rootcause_internals::RawReport;

    use crate::markers::{Dynamic, SendSync};

    /// A list of reports.
    ///
    /// It works like a `Vec<Report<C, Cloneable, T>>`, but only has the most
    /// common methods. The reports are always [`Cloneable`], so you cannot
    /// modify them in place. Cloning the list allocates a new list, but does
    /// not copy the reports.
    ///
    /// You can also create a list with [`FromIterator`], which accepts reports
    /// with any ownership and converts them. [`From`] is implemented for a
    /// `Vec` or an array of [`Cloneable`] reports, and for the conversions
    /// [`into_dynamic`] and [`into_local`].
    ///
    /// The [`Display`](core::fmt::Display) and [`Debug`](core::fmt::Debug)
    /// implementations format all of the reports with the installed [report
    /// formatter](crate::hooks::report_formatter).
    ///
    /// # Examples
    ///
    /// Trying several servers, and keeping all of the errors if none of them
    /// works:
    ///
    /// ```
    /// use rootcause::{prelude::*, report_collection::ReportCollection};
    ///
    /// fn connect(server: &str) -> Result<u32, Report> {
    ///     // ...
    /// #     match server {
    /// #         "backup" => Ok(7),
    /// #         _ => Err(report!("{server} is not reachable")),
    /// #     }
    /// }
    ///
    /// fn connect_to_any(servers: &[&str]) -> Result<u32, Report> {
    ///     let mut errors = ReportCollection::new();
    ///     for server in servers {
    ///         match connect(server) {
    ///             Ok(connection) => return Ok(connection),
    ///             Err(error) => errors.push(error.into_cloneable()),
    ///         }
    ///     }
    ///     Err(errors.context("No server is reachable").into_dynamic())
    /// }
    ///
    /// assert!(connect_to_any(&["main", "backup"]).is_ok());
    ///
    /// let report: Report = connect_to_any(&["main", "replica"]).unwrap_err();
    /// assert_eq!(report.children().len(), 2);
    /// ```
    ///
    /// [`Cloneable`]: crate::markers::Cloneable
    /// [`into_dynamic`]: ReportCollection::into_dynamic
    /// [`into_local`]: ReportCollection::into_local
    #[repr(transparent)]
    pub struct ReportCollection<
        Context: ?Sized + 'static = Dynamic,
        ThreadSafety: 'static = SendSync,
    > {
        /// # Safety
        ///
        /// The following safety invariants are guaranteed to be upheld as long
        /// as this struct exists:
        ///
        /// 1. Either the collection must be empty, `C` must either be a type
        ///    bounded by `Sized`, or C must be `Dynamic`.
        /// 2. Either the collection must be empty or `T` must either be
        ///    `SendSync` or `Local`.
        /// 3. If `C` is a `Sized` type: The contexts contained in all of the
        ///    reports in the `Vec` are of type `C`.
        /// 4. All references to these reports or any sub-reports are compatible
        ///    with shared ownership. Specifically there are no references with
        ///    an assumption that the strong_count is `1`.
        /// 5. If `T = SendSync`: All contexts and attachments in all of the
        ///    reports and all sub-reports must be `Send+Sync`.
        /// 6. If the mutable reference to this struct was created through
        ///    `Self::from_raw_mut` on a `&'a mut Vec<RawReport>`, then
        ///    invariant number 5 is upheld for the entire lifetime of the `&'a
        ///    mut Vec<RawReport>`.
        raw: Vec<RawReport>,
        _context: PhantomData<fn(Context) -> Context>,
        _thread_safety: PhantomData<ThreadSafety>,
    }

    impl<C: ?Sized, T> ReportCollection<C, T> {
        /// Creates a new [`ReportCollection`] from a vector of raw reports
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. Either the collection must be empty, `C` must either be a type
        ///    bounded by `Sized`, or C must be `Dynamic`.
        /// 2. Either the collection must be empty or `T` must either be
        ///    `SendSync` or `Local`.
        /// 3. If `C` is a `Sized` type: The contexts contained in all of the
        ///    reports in the `Vec` are of type `C`.
        /// 4. All references to these reports or any sub-reports are compatible
        ///    with shared ownership. Specifically there are no references with
        ///    an assumption that the strong_count is `1`.
        /// 5. If `T = SendSync`: All contexts and attachments in all of the
        ///    reports and all sub-reports must be `Send+Sync`
        #[must_use]
        pub(crate) unsafe fn from_raw(raw: Vec<RawReport>) -> Self {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Guaranteed by the caller
            // 2. Guaranteed by the caller
            // 3. Guaranteed by the caller
            // 4. Guaranteed by the caller
            // 5. Guaranteed by the caller
            // 6. Not applicable
            Self {
                raw,
                _context: PhantomData,
                _thread_safety: PhantomData,
            }
        }

        /// Creates a reference to a [`ReportCollection`] from reference to a
        /// vector of raw reports
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. Either the collection must be empty, `C` must either be a type
        ///    bounded by `Sized`, or C must be `Dynamic`.
        /// 2. Either the collection must be empty or `T` must either be
        ///    `SendSync` or `Local`.
        /// 3. If `C` is a `Sized` type: The contexts contained in all of the
        ///    reports in the `Vec` are of type `C`.
        /// 4. All references to these reports or any sub-reports are compatible
        ///    with shared ownership. Specifically there are no references with
        ///    an assumption that the strong_count is `1`.
        /// 5. If `T = SendSync`: All contexts and attachments in all of the
        ///    reports and all sub-reports must be `Send+Sync`
        #[must_use]
        pub(crate) unsafe fn from_raw_ref(raw: &Vec<RawReport>) -> &Self {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Guaranteed by the caller
            // 2. Guaranteed by the caller
            // 3. Guaranteed by the caller
            // 4. Guaranteed by the caller
            // 5. Guaranteed by the caller
            // 6. Not applicable
            let raw_ptr = core::ptr::from_ref(raw).cast::<Self>();

            // SAFETY:
            // - The raw pointer is derived from a valid reference with the same lifetime
            //   and representation
            // - Creating this reference does not violate any aliasing rules as we are only
            //   creating a shared reference
            // - The type invariants of `Self` are upheld as per the caller's guarantee
            unsafe { &*raw_ptr }
        }

        /// Creates a mutable reference to a [`ReportCollection`] from mutable
        /// reference
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. Either the collection must be empty, `C` must either be a type
        ///    bounded by `Sized`, or C must be `Dynamic`.
        /// 2. Either the collection must be empty or `T` must either be
        ///    `SendSync` or `Local`.
        /// 3. If `C` is a `Sized` type: The contexts contained in all of the
        ///    reports in the `Vec` are of type `C`.
        /// 4. All references to these reports or any sub-reports are compatible
        ///    with shared ownership. Specifically there are no references with
        ///    an assumption that the strong_count is `1`.
        /// 5. If `T = SendSync`: All contexts and attachments in all of the
        ///    reports and all sub-reports must be `Send+Sync`
        #[must_use]
        pub(crate) unsafe fn from_raw_mut(raw: &mut Vec<RawReport>) -> &mut Self {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Guaranteed by the caller
            // 2. Guaranteed by the caller
            // 3. Guaranteed by the caller
            // 4. Guaranteed by the caller
            // 5. Guaranteed by the caller
            // 6. We are not mutating the vector here, so the invariant is upheld here.
            let raw_ptr = core::ptr::from_mut(raw).cast::<Self>();

            // SAFETY:
            // - The raw pointer is derived from a valid reference with the same lifetime
            //   and representation
            // - Creating this reference does not violate any aliasing rules as we are only
            //   creating a mutable reference from a different reference that is no longer
            //   being used.
            // - The type invariants of `Self` are upheld as per the caller's guarantee
            unsafe { &mut *raw_ptr }
        }

        /// Consumes the [`ReportCollection`] and returns the inner raw reports
        #[must_use]
        pub(crate) fn into_raw(self) -> Vec<RawReport> {
            // SAFETY: We are destroying `self`, so we no longer
            // need to uphold invariants 1-5. Invariant 6 is not relevant as
            // we are consuming self and thus could not have been created through
            // `from_raw_mut`.
            self.raw
        }

        /// Provides access to the inner raw reports vector
        #[must_use]
        pub(crate) fn as_raw(&self) -> &Vec<RawReport> {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Upheld as the type parameters do not change.
            // 2. Upheld as the type parameters do not change.
            // 3. Upheld, as we are not allowing mutation
            // 4. Upheld, as we are not creating any such references
            // 5. Upheld, as we are not allowing mutation
            // 6. Not applicable, as we are not allowing mutation
            &self.raw
        }

        /// Provides mutable access to the inner raw reports vector
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. If the collection is mutated so that it becomes non-empty, then
        ///    `C` must either be a type bounded by `Sized`, or be `Dynamic`.
        /// 2. If the collection is mutated so that it becomes non-empty, then
        ///    `T` must either be `SendSync` or `Local`.
        /// 3. If `C` is a `Sized` type: No mutation is performed that would
        ///    invalidate the invariant that all contexts are of type `C`.
        /// 4. No mutation is performed that would invalidate the shared
        ///    ownership invariant.
        /// 5. If `T = SendSync`: No mutation is performed that invalidates the
        ///    invariant that all inner contexts and attachments are `Send +
        ///    Sync`.
        #[must_use]
        pub(crate) unsafe fn as_raw_mut(&mut self) -> &mut Vec<RawReport> {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Guaranteed by the caller
            // 2. Guaranteed by the caller
            // 3. Guaranteed by the caller
            // 4. Guaranteed by the caller
            // 5. Guaranteed by the caller
            // 6. Guaranteed by the caller
            &mut self.raw
        }
    }
}
pub use limit_field_access::ReportCollection;

impl<C: ?Sized, T> ReportCollection<C, T> {
    /// Creates an empty list, without allocating.
    ///
    /// If the compiler cannot infer the thread safety, use
    /// [`ReportCollection::new_sendsync`] or [`ReportCollection::new_local`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn new() -> Self {
        let reports = Vec::new();
        // SAFETY:
        // 1. The vector is empty, so this is upheld.
        // 2. The vector is empty, so this is upheld.
        // 3. We just created the empty Vec, so the invariants are upheld for all
        //    reports in it.
        // 4. We just created the empty Vec, so the invariants are upheld for all
        //    reports in it.
        // 5. We just created the empty Vec, so the invariants are upheld for all
        //    reports in it.
        unsafe { Self::from_raw(reports) }
    }

    /// Creates an empty list with space for at least `capacity` reports.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn with_capacity(capacity: usize) -> Self {
        let reports = Vec::with_capacity(capacity);
        // SAFETY: We just created the empty Vec, so there are no reports in it.
        // 1. No reports, so the invariants are upheld.
        // 2. No reports, so the invariants are upheld.
        // 3. No reports, so the invariants are upheld.
        // 4. No reports, so the invariants are upheld.
        // 5. No reports, so the invariants are upheld.
        unsafe { Self::from_raw(reports) }
    }

    /// Adds a report to the end of the list.
    ///
    /// The report has to be [`Cloneable`]. Use [`Report::into_cloneable`] to
    /// convert it. See [`ReportCollection`] for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn push(&mut self, report: Report<C, Cloneable, T>) {
        // SAFETY:
        // 1. The invariants of the pushed report guarantee this.
        // 2. The invariants of the pushed report guarantee that `T` is either `Local`
        //    or `SendSync`.
        // 3. The invariants of the pushed report guarantee this.
        // 4. The argument has `O=Cloneable`, so the invariants of the pushed report
        //    guarantee this.
        // 5. If `T = SendSync`: The invariants of the pushed report guarantee this.
        let raw = unsafe { self.as_raw_mut() };

        raw.push(report.into_raw())
    }

    /// Removes the last report and returns it, or returns `None` if the list is
    /// empty.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn pop(&mut self) -> Option<Report<C, Cloneable, T>> {
        // SAFETY:
        // 1. If the collection is already non-empty, `C` is already valid. Otherwise
        //    this will not modify it to become non-empty.
        // 2. If the collection is already non-empty, `T` is already valid. Otherwise
        //    this will not modify it to become non-empty.
        // 3. Removing an element does not change the types of contexts in the remaining
        //    elements.
        // 4. Removing an element does not invalidate the shared ownership properties of
        //    the remaining elements.
        // 5. Removing an element does not cause the remaining elements to stop being
        //    `Send + Sync`.
        let raw = unsafe { self.as_raw_mut() };

        let report = raw.pop()?;

        // SAFETY:
        // 1. Guaranteed by the invariants of the collection.
        // 2. `O=Cloneable`, so this is trivially true.
        // 3. Guaranteed by the invariants of the collection.
        // 4. If `C` is a `Sized` type: Guaranteed by the invariants of the collection.
        // 5. `O=Cloneable`, so this is trivially true.
        // 6. Guaranteed by the invariants of the collection.
        // 7. Guaranteed by the invariants of the collection.
        // 8. If `T = SendSync`: Guaranteed by the invariants of the collection.
        let report = unsafe { Report::<C, Cloneable, T>::from_raw(report) };

        Some(report)
    }

    /// Returns the number of reports. This does not include the children of the
    /// reports.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn len(&self) -> usize {
        self.as_raw().len()
    }

    /// Returns the number of reports that the list can contain without
    /// reallocating.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn capacity(&self) -> usize {
        self.as_raw().capacity()
    }

    /// Reserves space for at least `additional` more reports.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn reserve(&mut self, additional: usize) {
        // SAFETY:
        // 1. We only reserve space, so the invariants of the collection remain upheld.
        // 2. We only reserve space, so the invariants of the collection remain upheld.
        // 3. We only reserve space, so the invariants of the collection remain upheld.
        // 4. We only reserve space, so the invariants of the collection remain upheld.
        // 5. We only reserve space, so the invariants of the collection remain upheld.
        let raw = unsafe { self.as_raw_mut() };

        raw.reserve(additional)
    }

    /// Returns the report at the given index, or `None` if the index is out of
    /// bounds.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn get(&self, index: usize) -> Option<ReportRef<'_, C, Cloneable, T>> {
        let raw = self.as_raw().get(index)?.as_ref();

        // SAFETY:
        // 1. Guaranteed by the invariants of the collection.
        // 2. `O=Cloneable`, so this is trivially true.
        // 3. Guaranteed by the invariants of the collection.
        // 4. If `C` is a `Sized` type: Guaranteed by the invariants of the collection.
        // 5. Guaranteed by the invariants of the collection.
        // 6. Guaranteed by the invariants of the collection.
        // 7. If `T = SendSync`: Guaranteed by the invariants of the collection.
        let report = unsafe { ReportRef::<C, Cloneable, T>::from_raw(raw) };

        Some(report)
    }

    /// Returns `true` if there are no reports.
    ///
    /// Check this before you use [`ReportCollection::context`], which also
    /// creates a report if the list is empty.
    ///
    /// # Examples
    ///
    /// Continuing after an error, and returning all of the errors at the end:
    ///
    /// ```
    /// use rootcause::{prelude::*, report_collection::ReportCollection};
    ///
    /// fn delete(file: &str) -> Result<(), Report> {
    ///     // ...
    /// #     if file.starts_with("tmp/") { return Ok(()); }
    /// #     Err(report!("{file} is in use"))
    /// }
    ///
    /// fn delete_all(files: &[&str]) -> Result<(), Report> {
    ///     let mut errors = ReportCollection::new();
    ///     for file in files {
    ///         if let Err(error) = delete(file) {
    ///             errors.push(error.into_cloneable());
    ///         }
    ///     }
    ///     if errors.is_empty() {
    ///         Ok(())
    ///     } else {
    ///         Err(errors.context("Some files were not deleted").into_dynamic())
    ///     }
    /// }
    ///
    /// assert!(delete_all(&["tmp/a", "tmp/b"]).is_ok());
    ///
    /// let report: Report = delete_all(&["tmp/a", "log/b", "log/c"]).unwrap_err();
    /// assert_eq!(report.children().len(), 2);
    /// ```
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.as_raw().is_empty()
    }

    /// Returns an iterator over references to the reports.
    ///
    /// This does not include the children of the reports. Use
    /// [`ReportRef::iter_reports`] for that.
    ///
    /// # Examples
    ///
    /// Listing the direct causes of a report:
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// # let errors: rootcause::report_collection::ReportCollection =
    /// #     [report!("The disk is full"), report!("The server is offline")].into_iter().collect();
    /// # let report: Report<&str> = errors.context("No backup was created");
    /// # let report: Report = report.into_dynamic();
    /// let causes: Vec<String> = report
    ///     .children()
    ///     .iter()
    ///     .map(|child| child.format_current_context().to_string())
    ///     .collect();
    /// assert_eq!(causes, ["The disk is full", "The server is offline"]);
    /// ```
    pub fn iter(&self) -> ReportCollectionIter<'_, C, T> {
        let raw = self.as_raw();

        // SAFETY:
        // 1. Guaranteed by the invariants of the collection.
        // 2. Guaranteed by the invariants of the collection.
        // 3. Guaranteed by the invariants of the collection.
        // 4. Guaranteed by the invariants of the collection.
        // 5. Guaranteed by the invariants of the collection.
        unsafe { ReportCollectionIter::from_raw(raw) }
    }

    /// Formats the reports with the given formatter, instead of the installed
    /// one.
    ///
    /// The formatter can still use the installed context and attachment
    /// formatters. See [`Report::format_with`] for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn format_with<H>(&self, hook: &H) -> impl core::fmt::Display + core::fmt::Debug
    where
        H: crate::hooks::report_formatter::ReportFormatter,
    {
        let raw = self.as_raw();

        // SAFETY:
        // 1. `C=Dynamic`, so this is trivially true.
        // 2. `O=Uncloneable`, so this is trivially true.
        // 3. `T=Local`, so this is trivially true.
        // 4. For the called method we set `C=Dynamic`, so this is trivially true.
        // 5. For the called method we set `O=Uncloneable`, so this is trivially true.
        // 6. Guaranteed by the invariants of the collection.
        // 7. For the called method we set `T=Local`, so this is trivially true.
        let slice = unsafe {
            // @add-unsafe-context: Dynamic
            // @add-unsafe-context: rootcause_internals::RawReport
            // @add-unsafe-context: rootcause_internals::RawReportRef
            ReportRef::<Dynamic, Uncloneable, Local>::from_raw_slice(raw)
        };

        crate::util::format_helper(
            (slice, hook),
            |(slice, hook), formatter| {
                hook.format_reports(slice, formatter, FormattingFunction::Display)
            },
            |(slice, hook), formatter| {
                hook.format_reports(slice, formatter, FormattingFunction::Debug)
            },
        )
    }

    /// Converts the context type to [`Dynamic`], without copying the reports.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn into_dynamic(self) -> ReportCollection<Dynamic, T> {
        let raw = self.into_raw();

        // SAFETY:
        // 1. The invariants of the collection guarantee this.
        // 2. The invariants of the collection guarantee this.
        // 3. `C=Dynamic`, so this is trivially true.
        // 4. The invariants of the collection guarantee this.
        // 5. The invariants of the collection guarantee this.
        unsafe {
            // @add-unsafe-context: Dynamic
            ReportCollection::<Dynamic, T>::from_raw(raw)
        }
    }

    /// Returns the same list as a reference with the context type [`Dynamic`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn as_dynamic(&self) -> &ReportCollection<Dynamic, T> {
        let raw = self.as_raw();

        // SAFETY:
        // 1. The invariants of the collection guarantee this.
        // 2. The invariants of the collection guarantee this.
        // 3. `C=Dynamic`, so this is trivially true.
        // 4. The invariants of the collection guarantee this.
        // 5. The invariants of the collection guarantee this.
        unsafe {
            // @add-unsafe-context: Dynamic
            ReportCollection::<Dynamic, T>::from_raw_ref(raw)
        }
    }

    /// Converts the thread safety to [`Local`], without copying the reports.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn into_local(self) -> ReportCollection<C, Local> {
        let raw = self.into_raw();

        // SAFETY:
        // 1. The invariants of the collection guarantee this.
        // 2. `T=Local`, so this is trivially true.
        // 3. The invariants of the collection guarantee this.
        // 4. The invariants of the collection guarantee this.
        // 5. `T=Local`, so this is trivially true.
        unsafe { ReportCollection::<C, Local>::from_raw(raw) }
    }

    /// Returns the same list as a reference with the thread safety [`Local`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn as_local(&self) -> &ReportCollection<C, Local> {
        let raw = self.as_raw();

        // SAFETY:
        // 1. The invariants of the collection guarantee this.
        // 2. `T=Local`, so this is trivially true.
        // 3. The invariants of the collection guarantee this.
        // 4. The invariants of the collection guarantee this.
        // 5. `T=Local`, so this is trivially true.
        unsafe { ReportCollection::<C, Local>::from_raw_ref(raw) }
    }

    /// Creates a report with the given context, and with the reports as its
    /// children.
    ///
    /// This runs the [report creation hooks](crate::hooks::report_creation),
    /// which by default add the location of the caller. The context is
    /// formatted with [`handlers::Display`]. If the list is empty, the report
    /// has no children.
    ///
    /// To also add attachments, or to not run the hooks, use
    /// [`Report::from_parts`] or [`Report::from_parts_unhooked`].
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{prelude::*, report_collection::ReportCollection};
    ///
    /// let errors: ReportCollection = [report!("Empty name"), report!("Invalid age")]
    ///     .into_iter()
    ///     .collect();
    /// let report: Report<&str> = errors.context("Invalid form");
    /// println!("{report}");
    /// # let output = report.to_string();
    /// # assert!(output.contains(" ├─ ● Empty name\n"));
    /// # assert!(output.contains(" ╰─ ● Invalid age\n"));
    /// ```
    ///
    /// This prints:
    ///
    /// ```text
    ///  ● Invalid form
    ///  ├ src/main.rs:6
    ///  │
    ///  ├─ ● Empty name
    ///  │  ╰ src/main.rs:3
    ///  │
    ///  ╰─ ● Invalid age
    ///     ╰ src/main.rs:3
    /// ```
    #[track_caller]
    #[must_use]
    pub fn context<D>(self, context: D) -> Report<D, Mutable, T>
    where
        D: markers::ObjectMarkerFor<T> + core::fmt::Display + core::fmt::Debug,
    {
        self.context_custom::<handlers::Display, _>(context)
    }

    /// Like [`ReportCollection::context`], but uses the handler `H` to format
    /// the context.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    #[must_use]
    pub fn context_custom<H, D>(self, context: D) -> Report<D, Mutable, T>
    where
        D: markers::ObjectMarkerFor<T>,
        H: ContextHandler<D>,
    {
        Report::from_parts::<H>(context, self.into_dynamic(), ReportAttachments::new())
    }
}

impl<C: ?Sized> ReportCollection<C, SendSync> {
    /// Like [`ReportCollection::new`], but the thread safety is always
    /// [`SendSync`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn new_sendsync() -> Self {
        Self::new()
    }
}

impl<C: ?Sized> ReportCollection<C, Local> {
    /// Like [`ReportCollection::new`], but the thread safety is always
    /// [`Local`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn new_local() -> Self {
        Self::new()
    }
}

impl<C: ?Sized> Default for ReportCollection<C, SendSync> {
    fn default() -> Self {
        Self::new_sendsync()
    }
}

impl<C: ?Sized> Default for ReportCollection<C, Local> {
    fn default() -> Self {
        Self::new_local()
    }
}

impl<C: ?Sized, O, T> Extend<Report<C, O, T>> for ReportCollection<C, T>
where
    O: markers::ReportOwnershipMarker,
{
    fn extend<I: IntoIterator<Item = Report<C, O, T>>>(&mut self, iter: I) {
        let iter = iter.into_iter();
        self.reserve(iter.size_hint().0);
        for report in iter {
            self.push(report.into_cloneable());
        }
    }
}

impl<C: Sized, O, T> Extend<Report<C, O, T>> for ReportCollection<Dynamic, T>
where
    O: markers::ReportOwnershipMarker,
{
    fn extend<I: IntoIterator<Item = Report<C, O, T>>>(&mut self, iter: I) {
        let iter = iter.into_iter();
        self.reserve(iter.size_hint().0);
        for report in iter {
            self.push(report.into_dynamic().into_cloneable());
        }
    }
}

impl<'a, C: ?Sized, T> Extend<ReportRef<'a, C, Cloneable, T>> for ReportCollection<C, T> {
    fn extend<I: IntoIterator<Item = ReportRef<'a, C, Cloneable, T>>>(&mut self, iter: I) {
        let iter = iter.into_iter();
        self.reserve(iter.size_hint().0);
        for report in iter {
            self.push(report.clone_arc());
        }
    }
}

impl<'a, C: Sized, T> Extend<ReportRef<'a, C, Cloneable, T>> for ReportCollection<Dynamic, T> {
    fn extend<I: IntoIterator<Item = ReportRef<'a, C, Cloneable, T>>>(&mut self, iter: I) {
        let iter = iter.into_iter();
        self.reserve(iter.size_hint().0);
        for report in iter {
            self.push(report.clone_arc().into_dynamic());
        }
    }
}

impl<C: ?Sized, O, T> FromIterator<Report<C, O, T>> for ReportCollection<C, T>
where
    O: markers::ReportOwnershipMarker,
{
    fn from_iter<I: IntoIterator<Item = Report<C, O, T>>>(iter: I) -> Self {
        let mut siblings = ReportCollection::<C, T>::new();
        siblings.extend(iter);
        siblings
    }
}

impl<C: Sized, O, T> FromIterator<Report<C, O, T>> for ReportCollection<Dynamic, T>
where
    O: markers::ReportOwnershipMarker,
{
    fn from_iter<I: IntoIterator<Item = Report<C, O, T>>>(iter: I) -> Self {
        let mut siblings = ReportCollection::new();
        siblings.extend(iter);
        siblings
    }
}

impl<'a, C: ?Sized, T> FromIterator<ReportRef<'a, C, Cloneable, T>> for ReportCollection<C, T> {
    fn from_iter<I: IntoIterator<Item = ReportRef<'a, C, Cloneable, T>>>(iter: I) -> Self {
        let mut siblings = ReportCollection::new();
        siblings.extend(iter);
        siblings
    }
}

impl<'a, C: Sized, T> FromIterator<ReportRef<'a, C, Cloneable, T>>
    for ReportCollection<Dynamic, T>
{
    fn from_iter<I: IntoIterator<Item = ReportRef<'a, C, Cloneable, T>>>(iter: I) -> Self {
        let mut siblings = ReportCollection::new();
        siblings.extend(iter);
        siblings
    }
}

impl<C: ?Sized, T> core::fmt::Display for ReportCollection<C, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let raw = self.as_raw();

        // SAFETY:
        // 1. `C=Dynamic`, so this is trivially true.
        // 2. `O=Uncloneable`, so this is trivially true.
        // 3. `T=Local`, so this is trivially true.
        // 4. For the called method we set `C=Dynamic`, so this is trivially true.
        // 5. For the called method we set `O=Uncloneable`, so this is trivially true.
        // 6. Guaranteed by the invariants of the collection.
        // 7. For the called method we set `T=Local`, so this is trivially true.
        let slice = unsafe {
            // @add-unsafe-context: rootcause_internals::RawReport
            // @add-unsafe-context: rootcause_internals::RawReportRef
            // @add-unsafe-context: Dynamic
            ReportRef::<Dynamic, Uncloneable, Local>::from_raw_slice(raw)
        };

        crate::hooks::report_formatter::format_reports(slice, f, FormattingFunction::Display)
    }
}

impl<C: ?Sized, T> core::fmt::Debug for ReportCollection<C, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let raw = self.as_raw();

        // SAFETY:
        // 1. `C=Dynamic`, so this is trivially true.
        // 2. `O=Uncloneable`, so this is trivially true.
        // 3. `T=Local`, so this is trivially true.
        // 4. For the called method we set `C=Dynamic`, so this is trivially true.
        // 5. For the called method we set `O=Uncloneable`, so this is trivially true.
        // 6. Guaranteed by the invariants of the collection.
        // 7. For the called method we set `T=Local`, so this is trivially true.
        let slice = unsafe {
            // @add-unsafe-context: Dynamic
            // @add-unsafe-context: rootcause_internals::RawReport
            // @add-unsafe-context: rootcause_internals::RawReportRef
            ReportRef::<Dynamic, Uncloneable, Local>::from_raw_slice(raw)
        };

        crate::hooks::report_formatter::format_reports(slice, f, FormattingFunction::Debug)
    }
}

macro_rules! from_impls {
    ($(
        <
            $($param:ident),*
        >:
        $context1:ty => $context2:ty,
        $thread_safety1:ty => $thread_safety2:ty,
        [$($op:ident),*]
    ),* $(,)?) => {
        $(
            impl<$($param),*> From<ReportCollection<$context1, $thread_safety1>> for ReportCollection<$context2, $thread_safety2>
            {
                fn from(report_collection: ReportCollection<$context1, $thread_safety1>) -> Self {
                    report_collection
                        $(
                            .$op()
                        )*
                }
            }
        )*
    };
}

from_impls! {
    <C>: C => C, SendSync => Local, [into_local],
    <C>: C => Dynamic, SendSync => SendSync, [into_dynamic],
    <C>: C => Dynamic, SendSync => Local, [into_dynamic, into_local],
    <C>: C => Dynamic, Local => Local, [into_dynamic],
    <>: Dynamic => Dynamic, SendSync => Local, [into_local],
}

impl<C: ?Sized, T> From<Vec<Report<C, Cloneable, T>>> for ReportCollection<C, T> {
    fn from(reports: Vec<Report<C, Cloneable, T>>) -> Self {
        reports.into_iter().collect()
    }
}

impl<const N: usize, C: ?Sized, T> From<[Report<C, Cloneable, T>; N]> for ReportCollection<C, T> {
    fn from(reports: [Report<C, Cloneable, T>; N]) -> Self {
        reports.into_iter().collect()
    }
}

impl<C: ?Sized, T> Unpin for ReportCollection<C, T> {}

// SAFETY: The `SendSync` marker guarantees that all reports are `Send + Sync`
// so the collection can safely implement `Send` and `Sync`.
unsafe impl<C: ?Sized> Send for ReportCollection<C, SendSync> {}

// SAFETY: The `SendSync` marker guarantees that all reports are `Send + Sync`
// so the collection can safely implement `Send` and `Sync`.
unsafe impl<C: ?Sized> Sync for ReportCollection<C, SendSync> {}

impl<C: ?Sized, T> IntoIterator for ReportCollection<C, T> {
    type IntoIter = ReportCollectionIntoIter<C, T>;
    type Item = Report<C, Cloneable, T>;

    fn into_iter(self) -> Self::IntoIter {
        let raw = self.into_raw();

        // SAFETY:
        // 1. Guaranteed by the invariants of the collection.
        // 2. Guaranteed by the invariants of the collection.
        // 3. Guaranteed by the invariants of the collection.
        // 4. Guaranteed by the invariants of the collection.
        // 5. Guaranteed by the invariants of the collection.
        unsafe { ReportCollectionIntoIter::<C, T>::from_raw(raw) }
    }
}

impl<'a, C: ?Sized, T> IntoIterator for &'a ReportCollection<C, T> {
    type IntoIter = ReportCollectionIter<'a, C, T>;
    type Item = ReportRef<'a, C, Cloneable, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<C: ?Sized, T> Clone for ReportCollection<C, T> {
    fn clone(&self) -> Self {
        self.iter().map(|child| child.clone_arc()).collect()
    }
}

#[cfg(test)]
mod tests {
    use alloc::string::String;

    use super::*;

    #[allow(dead_code)]
    struct NonSend(*const ());
    static_assertions::assert_not_impl_any!(NonSend: Send, Sync);

    #[test]
    fn test_report_collection_send_sync() {
        static_assertions::assert_impl_all!(ReportCollection<(), SendSync>: Send, Sync);
        static_assertions::assert_impl_all!(ReportCollection<String, SendSync>: Send, Sync);
        static_assertions::assert_impl_all!(ReportCollection<NonSend, SendSync>: Send, Sync); // This still makes sense, since you won't actually be able to construct this report
        static_assertions::assert_impl_all!(ReportCollection<Dynamic, SendSync>: Send, Sync);

        static_assertions::assert_not_impl_any!(ReportCollection<(), Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportCollection<String, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportCollection<NonSend, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportCollection<Dynamic, Local>: Send, Sync);
    }

    #[test]
    fn test_report_collection_unpin() {
        static_assertions::assert_impl_all!(ReportCollection<(), SendSync>: Unpin);
        static_assertions::assert_impl_all!(ReportCollection<String, SendSync>: Unpin);
        static_assertions::assert_impl_all!(ReportCollection<NonSend, SendSync>: Unpin); // This still makes sense, since you won't actually be able to construct this report
        static_assertions::assert_impl_all!(ReportCollection<Dynamic, SendSync>: Unpin);

        static_assertions::assert_impl_all!(ReportCollection<(), Local>: Unpin);
        static_assertions::assert_impl_all!(ReportCollection<String, Local>: Unpin);
        static_assertions::assert_impl_all!(ReportCollection<NonSend, Local>: Unpin);
        static_assertions::assert_impl_all!(ReportCollection<Dynamic, Local>: Unpin);
    }

    #[test]
    fn test_report_collection_copy_clone() {
        static_assertions::assert_impl_all!(ReportCollection<(), SendSync>: Clone);
        static_assertions::assert_impl_all!(ReportCollection<String, SendSync>: Clone);
        static_assertions::assert_impl_all!(ReportCollection<NonSend, SendSync>: Clone); // This still makes sense, since you won't actually be able to construct this report
        static_assertions::assert_impl_all!(ReportCollection<Dynamic, SendSync>: Clone);

        static_assertions::assert_impl_all!(ReportCollection<(), Local>: Clone);
        static_assertions::assert_impl_all!(ReportCollection<String, Local>: Clone);
        static_assertions::assert_impl_all!(ReportCollection<NonSend, Local>: Clone);
        static_assertions::assert_impl_all!(ReportCollection<Dynamic, Local>: Clone);

        static_assertions::assert_not_impl_any!(ReportCollection<(), SendSync>: Copy);
        static_assertions::assert_not_impl_any!(ReportCollection<String, SendSync>: Copy);
        static_assertions::assert_not_impl_any!(ReportCollection<NonSend, SendSync>: Copy); // This still makes sense, since you won't actually be able to construct this report_collection collection
        static_assertions::assert_not_impl_any!(ReportCollection<Dynamic, SendSync>: Copy);

        static_assertions::assert_not_impl_any!(ReportCollection<(), Local>: Copy);
        static_assertions::assert_not_impl_any!(ReportCollection<String, Local>: Copy);
        static_assertions::assert_not_impl_any!(ReportCollection<NonSend, Local>: Copy);
        static_assertions::assert_not_impl_any!(ReportCollection<Dynamic, Local>: Copy);
    }
}
