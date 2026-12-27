use core::{
    any::{Any, TypeId},
    marker::PhantomData,
};

use rootcause_internals::{
    RawReport,
    handlers::{ContextFormattingStyle, FormattingFunction},
};

use crate::{
    ReportConversion, ReportIter, ReportMut, ReportRef,
    handlers::{self, ContextHandler},
    markers::{
        self, Cloneable, Dynamic, Local, Mutable, ReportOwnershipMarker, SendSync, Uncloneable,
    },
    report::iter::DowncastIterator,
    report_attachment::ReportAttachment,
    report_attachments::ReportAttachments,
    report_collection::ReportCollection,
    util::ErrorNoSourceWrapper,
};

/// FIXME: Once rust-lang/rust#132922 gets resolved, we can make the `raw` field
/// an unsafe field and remove this module.
mod limit_field_access {
    use core::marker::PhantomData;

    use rootcause_internals::{RawReport, RawReportMut, RawReportRef};

    use crate::markers::{self, Dynamic, Mutable, SendSync};

    /// An error report, consisting of a context, attachments and child reports.
    ///
    /// The context is the error itself, which can be an error type or any other
    /// value. The attachments are details about the error, and the children are
    /// the reports that caused it.
    ///
    /// Reports are normally created with [`report!`](crate::report!), with the
    /// `?` operator, or with one of the
    /// [`ResultExt`](crate::prelude::ResultExt) methods on a `Result`.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// let report: Report<&str> = report!("Connection refused")
    ///     .attach("host: db.example.com")
    ///     .context("Failed to load user");
    /// println!("{report}");
    /// # let output = report.to_string();
    /// # let lines: Vec<&str> = output.lines().filter(|line| !line.contains(".rs:")).collect();
    /// # assert_eq!(lines, [
    /// #     "",
    /// #     " ● Failed to load user",
    /// #     " │",
    /// #     " ● Connection refused",
    /// #     " ╰ host: db.example.com",
    /// # ]);
    /// ```
    ///
    /// This prints:
    ///
    /// ```text
    ///  ● Failed to load user
    ///  ├ src/main.rs:5
    ///  │
    ///  ● Connection refused
    ///  ├ src/main.rs:3
    ///  ╰ host: db.example.com
    /// ```
    ///
    /// # Type parameters
    ///
    /// See the [`markers`](crate::markers) module for more details.
    ///
    /// - The context is either a specific type, or [`Dynamic`] if the type is
    ///   not known at compile time.
    /// - The ownership is either [`Mutable`] or [`Cloneable`]. A [`Mutable`]
    ///   report has a single owner and can be modified. A [`Cloneable`] report
    ///   can have several owners, so its context and attachments cannot be
    ///   modified. Cloning it only increments a reference count.
    /// - The thread safety is either [`SendSync`] or [`Local`]. Only
    ///   [`SendSync`] reports can be sent to other threads. All of their
    ///   contexts and attachments must be `Send + Sync`.
    ///
    /// A report has the size of a pointer, so `Result<T, Report>` stays small. The
    /// [`rootcause-internals`] crate describes how the data is stored.
    ///
    /// # Conversions
    ///
    /// These conversions of the type parameters always succeed, and do not allocate
    /// or copy the report. [`From`] is implemented for them and their combinations,
    /// so `?` and `.into()` also work. The opposite direction needs a check or a
    /// new report:
    ///
    /// - [`into_dynamic`](Report::into_dynamic). The opposite is
    ///   [`downcast_report`](Report::downcast_report), which checks the type of
    ///   the context.
    /// - [`into_cloneable`](Report::into_cloneable). The opposite is
    ///   [`try_into_mutable`](Report::try_into_mutable), which checks that there
    ///   are no other owners. You can also use [`context`](Report::context) to
    ///   create a new [`Mutable`] report with this one as its child.
    /// - [`into_local`](Report::into_local). There is no opposite, but the
    ///   [`rootcause-preformat`] crate can create a [`SendSync`] report where the
    ///   values are formatted as strings.
    ///
    /// [`rootcause-internals`]: rootcause_internals
    /// [`rootcause-preformat`]: https://docs.rs/rootcause-preformat
    ///
    /// # Formatting
    ///
    /// Reports are formatted by the installed [report
    /// formatter](crate::hooks::report_formatter). Use
    /// [`format_with`](Report::format_with) to choose a formatter for a single
    /// report.
    ///
    /// [`Local`]: crate::markers::Local
    /// [`Mutable`]: crate::markers::Mutable
    /// [`Cloneable`]: crate::markers::Cloneable
    /// [`SendSync`]: crate::markers::SendSync
    #[repr(transparent)]
    pub struct Report<
        Context: ?Sized + 'static = Dynamic,
        Ownership: 'static = Mutable,
        ThreadSafety: 'static = SendSync,
    > {
        /// # Safety
        ///
        /// The following safety invariants are guaranteed to be upheld as long
        /// as this struct exists:
        ///
        /// 1. `C` must either be a type bounded by `Sized`, or `Dynamic`.
        /// 2. `O` must either be `Mutable` or `Cloneable`.
        /// 3. `T` must either be `SendSync` or `Local`.
        /// 4. If `C` is a `Sized` type: The context embedded in the report must
        ///    be of type `C`
        /// 5. If `O = Mutable`: This is the unique owner of the report. More
        ///    specifically this means that the strong count of the underlying
        ///    `triomphe::Arc` is exactly 1.
        /// 6. If `O = Cloneable`: All other references to this report are
        ///    compatible with shared ownership. Specifically there are no
        ///    references with an assumption that the strong_count is `1`.
        /// 7. All references to any sub-reports of this report are compatible
        ///    with shared ownership. Specifically there are no references with
        ///    an assumption that the strong_count is `1`.
        /// 8. If `T = SendSync`: All contexts and attachments in the report and
        ///    all sub-reports must be `Send+Sync`.
        raw: RawReport,
        _context: PhantomData<fn(Context) -> Context>,
        _ownership: PhantomData<Ownership>,
        _thread_safety: PhantomData<ThreadSafety>,
    }

    impl<C: ?Sized, O, T> Report<C, O, T> {
        /// Creates a new [`Report`] from a [`RawReport`]
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. `C` must either be a type bounded by `Sized`, or `Dynamic`.
        /// 2. `O` must either be `Mutable` or `Cloneable`.
        /// 3. `T` must either be `SendSync` or `Local`.
        /// 4. If `C` is a `Sized` type: The context embedded in the report must
        ///    be of type `C`
        /// 5. If `O = Mutable`: This is the unique owner of the report. More
        ///    specifically this means that the strong count of the underlying
        ///    `triomphe::Arc` is exactly 1.
        /// 6. If `O = Cloneable`: All other references to this report are
        ///    compatible with shared ownership. Specifically there are no
        ///    references with an assumption that the strong_count is `1`.
        /// 7. All references to any sub-reports of this report are compatible
        ///    with shared ownership. Specifically there are no references with
        ///    an assumption that the strong_count is `1`.
        /// 8. If `T = SendSync`: All contexts and attachments in the report and
        ///    all sub-reports must be `Send+Sync`.
        #[must_use]
        pub(crate) unsafe fn from_raw(raw: RawReport) -> Self {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Guaranteed by the caller
            // 2. Guaranteed by the caller
            // 3. Guaranteed by the caller
            // 4. Guaranteed by the caller
            // 5. Guaranteed by the caller
            // 6. Guaranteed by the caller
            // 7. Guaranteed by the caller
            // 8. Guaranteed by the caller
            Self {
                raw,
                _context: PhantomData,
                _ownership: PhantomData,
                _thread_safety: PhantomData,
            }
        }

        /// Consumes the [`Report`] and returns the inner [`RawReport`].
        #[must_use]
        pub(crate) fn into_raw(self) -> RawReport {
            // SAFETY: We are destroying `self`, so we no longer
            // need to uphold any safety invariants.
            self.raw
        }

        /// Creates a lifetime-bound [`RawReportRef`] from the inner
        /// [`RawReport`].
        #[must_use]
        pub(crate) fn as_raw_ref(&self) -> RawReportRef<'_> {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Upheld as the type parameters do not change.
            // 2. Upheld as the type parameters do not change.
            // 3. Upheld as the type parameters do not change.
            // 4. Trivially upheld, as no mutation occurs
            // 5. The only way to break this would be to call `RawReportRef::clone_arc`, but
            //    that method has a `safety` requirement that the caller must ensure that no
            //    owners exist which are incompatible with shared ownership. Since `self` is
            //    incompatible with shared ownership when `O=Mutable`, this cannot happen.
            // 6. Trivially upheld, as no mutation occurs
            // 7. Upheld, as this does not create any such references.
            // 8. Trivially upheld, as no mutation occurs
            let raw = &self.raw;

            raw.as_ref()
        }
    }

    impl<C: ?Sized, T> Report<C, markers::Mutable, T> {
        /// Creates a lifetime-bound [`RawReportMut`] from the inner
        /// [`RawReport`].
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. If `T = SendSync`, no objects are added to the report through
        ///    this that are not `Send+Sync`
        #[must_use]
        pub(crate) unsafe fn as_raw_mut(&mut self) -> RawReportMut<'_> {
            // SAFETY: We need to uphold the safety invariants of the raw field:
            // 1. Upheld as the type parameters do not change.
            // 2. Upheld as the type parameters do not change.
            // 3. Upheld as the type parameters do not change.
            // 4. While mutation of the context is possible through this reference, it is
            //    not possible to change the type of the context. Therefore this invariant
            //    is upheld.
            // 5. The only way to break this would be to call `RawReportRef::clone_arc`, but
            //    that method has a `safety` requirement that the caller must ensure that no
            //    owners exist which are incompatible with shared ownership. Since `self` is
            //    the unique owner, this cannot happen.
            // 6. `O = Mutable`, so this is trivially upheld.
            // 7. Upheld, as this does not create any such references.
            // 8. The caller guarantees that the current report is not modified in an
            //    incompatible way and it is not possible to mutate the sub-reports.
            let raw = &mut self.raw;

            // SAFETY:
            // 1. This method is in an impl for `Report<C, Mutable, T>`, which means that we
            //    can invoke our own safety invariant to show that this is indeed the unique
            //    owner of the report.
            unsafe { raw.as_mut() }
        }
    }
}

pub use limit_field_access::Report;

impl<C: Sized, T> Report<C, Mutable, T> {
    /// Creates a report from an error.
    ///
    /// This runs the [report creation hooks](crate::hooks::report_creation),
    /// which by default add the location of the caller. The context is
    /// formatted with [`handlers::Error`].
    ///
    /// The [`report!`](crate::report!) macro does the same, but also accepts
    /// contexts that do not implement [`Error`](core::error::Error). If the
    /// compiler cannot infer the thread safety, use [`Report::new_sendsync`] or
    /// [`Report::new_local`].
    ///
    /// # Examples
    ///
    /// ```
    /// use std::string::FromUtf8Error;
    ///
    /// use rootcause::prelude::*;
    ///
    /// let error: FromUtf8Error = String::from_utf8(vec![0xff]).unwrap_err();
    /// let report: Report<FromUtf8Error> = Report::new(error);
    /// // The location of the caller
    /// assert_eq!(report.attachments().len(), 1);
    /// ```
    #[track_caller]
    #[must_use]
    pub fn new(context: C) -> Self
    where
        C: markers::ObjectMarkerFor<T> + core::error::Error,
    {
        Self::new_custom::<handlers::Error>(context)
    }

    /// Like [`Report::new`], but uses the handler `H` to format the context.
    ///
    /// The context does not have to implement [`Error`](core::error::Error).
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    #[must_use]
    pub fn new_custom<H>(context: C) -> Self
    where
        C: markers::ObjectMarkerFor<T>,
        H: ContextHandler<C>,
    {
        Self::from_parts::<H>(context, ReportCollection::new(), ReportAttachments::new())
    }

    /// Creates a report from a context, children and attachments.
    ///
    /// This runs the [report creation hooks](crate::hooks::report_creation),
    /// which can add more attachments. By default, this includes the location
    /// of the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{
    ///     prelude::*, report_attachments::ReportAttachments, report_collection::ReportCollection,
    /// };
    ///
    /// let failures: ReportCollection = [report!("Disk full"), report!("Permission denied")]
    ///     .into_iter()
    ///     .collect();
    /// let report: Report<String> = Report::from_parts::<handlers::Display>(
    ///     format!("{} files could not be written", failures.len()),
    ///     failures,
    ///     ReportAttachments::new(),
    /// );
    /// assert_eq!(report.current_context(), "2 files could not be written");
    /// assert_eq!(report.children().len(), 2);
    /// ```
    #[track_caller]
    #[must_use]
    pub fn from_parts<H>(
        context: C,
        children: ReportCollection<Dynamic, T>,
        attachments: ReportAttachments<T>,
    ) -> Self
    where
        C: markers::ObjectMarkerFor<T>,
        H: ContextHandler<C>,
    {
        let mut report: Self = Self::from_parts_unhooked::<H>(context, children, attachments);
        C::run_creation_hooks(report.as_mut().into_dynamic());
        report
    }

    /// Like [`Report::from_parts`], but does not run the hooks.
    ///
    /// The report only has the attachments that you provide, so it does not
    /// contain the location of the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{
    ///     prelude::*, report_attachments::ReportAttachments, report_collection::ReportCollection,
    /// };
    ///
    /// // For a test that compares the whole output
    /// let report: Report<&str> = Report::from_parts_unhooked::<handlers::Display>(
    ///     "Invalid checksum",
    ///     ReportCollection::new(),
    ///     ReportAttachments::new(),
    /// );
    /// assert_eq!(report.to_string(), "\n ● Invalid checksum\n");
    /// ```
    #[track_caller]
    #[must_use]
    pub fn from_parts_unhooked<H>(
        context: C,
        children: ReportCollection<Dynamic, T>,
        attachments: ReportAttachments<T>,
    ) -> Self
    where
        C: markers::ObjectMarkerFor<T>,
        H: ContextHandler<C>,
    {
        let raw = RawReport::new::<C, H>(context, children.into_raw(), attachments.into_raw());

        // SAFETY:
        // 1. `C` is bounded by `Sized`, so this is upheld.
        // 2. `O=Mutable`, so this is trivially upheld.
        // 3. `C` is bounded by `markers::ObjectMarkerFor<T>` and this can only be
        //    implemented for `T=Local` and `T=SendSync`, so this is
        //   upheld.
        // 4. We just created the report and the `C` does indeed match.
        // 5. We just created the report and we are the unique owner.
        // 6. `O=Mutable`, so this is trivially upheld.
        // 7. This is guaranteed by the invariants of the `ReportCollection` we used to
        //    create the raw report.
        // 8. If `T=Local`, then this is trivially true. If `T=SendSync`, then we have
        //    `C: ObjectMarkerFor<SendSync>`, so the context is `Send+Sync`.
        //    Additionally the invariants of the `ReportCollection` and
        //    `ReportAttachments` guarantee that the children and attachments are
        //    `Send+Sync` as well.
        unsafe {
            // @add-unsafe-context: ReportCollection
            // @add-unsafe-context: ReportAttachments
            // @add-unsafe-context: markers::ObjectMarkerFor
            Report::<C, Mutable, T>::from_raw(raw)
        }
    }

    /// Splits the report into its context, children and attachments.
    ///
    /// The report can be put back together with
    /// [`Report::from_parts_unhooked`]. The [handler](crate::handlers) of the
    /// context is not returned, so you need to specify it again.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// let report: Report<&str> = report!("Disk full").context("Failed to write file");
    /// let (context, children, _attachments) = report.into_parts();
    /// assert_eq!(context, "Failed to write file");
    /// assert_eq!(children.len(), 1);
    /// ```
    #[must_use]
    pub fn into_parts(self) -> (C, ReportCollection<Dynamic, T>, ReportAttachments<T>) {
        let raw = self.into_raw();

        // SAFETY:
        // 1. This is guaranteed by the invariants of this type.
        // 2. Since `O=Mutable` and we are consuming `self`, then this is guaranteed to
        //    be the unique owner of the report. We also know that there are no other
        //    references such as `ReportRef` or `ReportMut` active, as those would
        //    require a borrow of `self`.
        let (context, children, attachments) = unsafe { raw.into_parts() };

        // SAFETY:
        // 1. `C=Dynamic` for the created collection, so this is trivially true.
        // 2. The invariants of this type guarantee that `T` is either `Local` or
        //    `SendSync`.
        // 3. `C=Dynamic` for the created collection, so this is trivially true.
        // 4. This is guaranteed by the invariants of this type.
        // 5. If `T=Local`, then this is trivially true. If `T=SendSync`, then this is
        //    guaranteed by the invariants of this type.
        let children = unsafe { ReportCollection::<Dynamic, T>::from_raw(children) };

        // SAFETY:
        // 1. `T` is guaranteed to either be `Local` or `SendSync` by the invariants of
        //    this type.
        // 2. If `T=Local`, then this is trivially true. If `T=SendSync`, then this is
        //    guaranteed by the invariants of this type.
        let attachments = unsafe { ReportAttachments::<T>::from_raw(attachments) };

        (context, children, attachments)
    }

    /// Returns the context, and drops the children and attachments.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::num::ParseIntError;
    ///
    /// use rootcause::prelude::*;
    ///
    /// # fn parse_port(input: &str) -> Result<u16, Report<ParseIntError>> {
    /// #     input.parse().into_report()
    /// # }
    /// // Calls a function that uses reports, from one that does not
    /// fn parse(input: &str) -> Result<u16, ParseIntError> {
    ///     parse_port(input).map_err(|report| report.into_current_context())
    /// }
    /// # assert_eq!(parse("80").unwrap(), 80);
    /// # assert!(parse("http").is_err());
    /// ```
    #[must_use]
    pub fn into_current_context(self) -> C {
        self.into_parts().0
    }

    /// Returns a mutable reference to the context.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// let mut report: Report<String> = report!(String::from("Disk full"));
    /// report.current_context_mut().push_str(" on /dev/sda1");
    /// assert_eq!(report.current_context(), "Disk full on /dev/sda1");
    /// ```
    #[must_use]
    pub fn current_context_mut(&mut self) -> &mut C {
        self.as_mut().into_current_context_mut()
    }

    /// Replaces the context by applying a function to it.
    ///
    /// The attachments, children and location of the report are preserved. The
    /// new context is formatted with [`handlers::Display`]. This does not show
    /// its [`source`](core::error::Error::source), so its `Display` output
    /// should include the original error.
    ///
    /// See
    /// [`ResultExt::context_transform`](crate::prelude::ResultExt::context_transform)
    /// for an example, and [`examples/context_methods.rs`] for a comparison
    /// with the other `context` methods.
    ///
    /// [`examples/context_methods.rs`]: https://github.com/rootcause-rs/rootcause/blob/main/examples/context_methods.rs
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    pub fn context_transform<F, D>(self, f: F) -> Report<D, Mutable, T>
    where
        F: FnOnce(C) -> D,
        D: markers::ObjectMarkerFor<T> + core::fmt::Display + core::fmt::Debug,
    {
        let (context, children, attachments) = self.into_parts();
        let new_context = f(context);

        Report::from_parts_unhooked::<handlers::Display>(new_context, children, attachments)
    }
}

impl<C: ?Sized, T> Report<C, Mutable, T> {
    /// Returns a [`ReportMut`] that borrows the report.
    ///
    /// See [`ReportMut`] for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn as_mut(&mut self) -> ReportMut<'_, C, T> {
        // SAFETY:
        // 1. If `T=Local`, then this is trivially true. If `T=SendSync`, then we are
        //    not allowed to mutate the returned raw report in a way that adds
        //    non-`Send+Sync` objects. However the invariants of the created `ReportMut`
        //    guarantee that no such mutation can occur.
        let raw = unsafe { self.as_raw_mut() };

        // SAFETY:
        // 1. This is guaranteed by the invariants of this type.
        // 2. This is guaranteed by the invariants of this type.
        // 3. This is guaranteed by the invariants of this type.
        // 4. This is guaranteed by the invariants of this type.
        // 5. This is guaranteed by the invariants of this type.
        // 6. This is guaranteed by the invariants of this type.
        // 7. We have a `&mut self`. This means that there are no other borrows active
        //    to `self`. We also know that this is the unique owner of the report, so
        //    there are no other references to it through different ownership. This
        //    means that there are no other references to this report at all, so there
        //    cannot be any incompatible references.
        unsafe { ReportMut::from_raw(raw) }
    }

    /// Adds an attachment to the report.
    ///
    /// The attachment is formatted with [`handlers::Display`]. If you only have
    /// a mutable reference to the report, use [`Report::attachments_mut`].
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// let report: Report = report!("Connection refused").attach("host: db.example.com");
    /// assert!(report.to_string().contains("host: db.example.com"));
    /// ```
    #[must_use]
    pub fn attach<A>(mut self, attachment: A) -> Self
    where
        A: markers::ObjectMarkerFor<T> + core::fmt::Display + core::fmt::Debug,
    {
        self.attachments_mut()
            .push(ReportAttachment::new(attachment).into_dynamic());
        self
    }

    /// Like [`Report::attach`], but uses the handler `H` to format the
    /// attachment.
    ///
    /// See
    /// [`ResultExt::attach_custom`](crate::prelude::ResultExt::attach_custom)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn attach_custom<H, A>(mut self, attachment: A) -> Self
    where
        A: markers::ObjectMarkerFor<T>,
        H: handlers::AttachmentHandler<A>,
    {
        self.attachments_mut()
            .push(ReportAttachment::new_custom::<H>(attachment).into_dynamic());
        self
    }

    /// Returns a mutable reference to the children.
    ///
    /// You can add and remove children, but not modify them in place, because
    /// they are always [`Cloneable`].
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// let mut report: Report = report!("All servers are unavailable");
    /// for server in ["a.example.com", "b.example.com"] {
    ///     let failure: Report = report!("Timeout").attach(format!("host: {server}"));
    ///     report.children_mut().push(failure.into_cloneable());
    /// }
    /// assert_eq!(report.children().len(), 2);
    /// ```
    #[must_use]
    pub fn children_mut(&mut self) -> &mut ReportCollection<Dynamic, T> {
        self.as_mut().into_children_mut()
    }

    /// Returns a mutable reference to the attachments.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// # let proxy: Option<&'static str> = Some("proxy.example.com");
    /// let mut report: Report = report!("Connection refused");
    /// if let Some(proxy) = proxy {
    ///     report.attachments_mut().push(format!("proxy: {proxy}").into());
    /// }
    /// # assert!(report.to_string().contains("proxy: proxy.example.com"));
    /// ```
    #[must_use]
    pub fn attachments_mut(&mut self) -> &mut ReportAttachments<T> {
        self.as_mut().into_attachments_mut()
    }

    /// Like [`Report::current_context_as_any`], but returns a mutable
    /// reference.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn current_context_as_any_mut(&mut self) -> &mut (dyn Any + 'static) {
        self.as_mut().into_current_context_as_any_mut()
    }
}

impl<C: ?Sized, O, T> Report<C, O, T> {
    /// Creates a new report with the given context, and adds this report as its
    /// child.
    ///
    /// This runs the [report creation hooks](crate::hooks::report_creation) for
    /// the new report, which by default add the location of the caller.
    ///
    /// The new context is formatted with [`handlers::Display`]. This does not
    /// show its [`source`](core::error::Error::source). Use
    /// [`Report::context_custom`] with [`handlers::Error`] if you need that.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// let report: Report<&str> = report!("Connection refused").context("Failed to load user");
    /// assert_eq!(report.current_context(), &"Failed to load user");
    ///
    /// let cause = report.children().get(0).unwrap();
    /// assert_eq!(cause.format_current_context().to_string(), "Connection refused");
    /// ```
    #[track_caller]
    #[must_use]
    pub fn context<D>(self, context: D) -> Report<D, Mutable, T>
    where
        D: markers::ObjectMarkerFor<T> + core::fmt::Display + core::fmt::Debug,
    {
        self.context_custom::<handlers::Display, _>(context)
    }

    /// Like [`Report::context`], but uses the handler `H` to format the new
    /// context.
    ///
    /// See
    /// [`ResultExt::context_custom`](crate::prelude::ResultExt::context_custom)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    #[must_use]
    pub fn context_custom<H, D>(self, context: D) -> Report<D, Mutable, T>
    where
        D: markers::ObjectMarkerFor<T>,
        H: ContextHandler<D>,
    {
        Report::from_parts::<H>(
            context,
            ReportCollection::from([self.into_dynamic().into_cloneable()]),
            ReportAttachments::<T>::new(),
        )
    }

    /// Converts the report to one with the context `D`, using its
    /// [`ReportConversion`] impl.
    ///
    /// See [`ReportConversion`] for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    #[must_use]
    pub fn context_to<D: ReportConversion<C, O, T>>(self) -> Report<D, Mutable, T> {
        D::convert_report(self)
    }

    /// Returns the children.
    ///
    /// See [`Report::context`] for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn children(&self) -> &ReportCollection<Dynamic, T> {
        self.as_uncloneable_ref().children()
    }

    /// Returns the attachments.
    ///
    /// This includes the attachments that were added by hooks, such as the
    /// location where the report was created.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{hooks::builtin_hooks::location::Location, prelude::*};
    ///
    /// let report: Report = report!("Connection refused");
    /// let location: Option<&Location> = report
    ///     .attachments()
    ///     .iter()
    ///     .find_map(|attachment| attachment.downcast_inner());
    /// assert!(location.is_some());
    /// ```
    #[must_use]
    pub fn attachments(&self) -> &ReportAttachments<T> {
        self.as_uncloneable_ref().attachments()
    }

    /// Converts the context type to [`Dynamic`].
    ///
    /// Use [`Report::downcast_report`] to convert the report back.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// // Reports with different context types in the same `Vec`
    /// let reports: Vec<Report> = vec![
    ///     report!("http".parse::<u16>().unwrap_err()).into_dynamic(),
    ///     report!("maybe".parse::<bool>().unwrap_err()).into_dynamic(),
    /// ];
    /// assert_eq!(reports.len(), 2);
    /// ```
    #[must_use]
    pub fn into_dynamic(self) -> Report<Dynamic, O, T> {
        let raw = self.into_raw();

        // SAFETY:
        // 1. `C=Dynamic`, so this is trivially true.
        // 2. This is guaranteed by the invariants of this type.
        // 3. This is guaranteed by the invariants of this type.
        // 4. `C=Dynamic`, so this is trivially true.
        // 5. This is guaranteed by the invariants of this type.
        // 6. This is guaranteed by the invariants of this type.
        // 7. This is guaranteed by the invariants of this type.
        // 8. This is guaranteed by the invariants of this type.
        unsafe {
            // @add-unsafe-context: Dynamic
            Report::<Dynamic, O, T>::from_raw(raw)
        }
    }

    /// Converts the ownership to [`Cloneable`].
    ///
    /// Cloning the report only increments a reference count. The context,
    /// attachments and children are shared, and cannot be modified. Use
    /// [`Report::try_into_mutable`] to convert the report back.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{markers::Cloneable, prelude::*};
    ///
    /// // One failure that is the cause of two other reports
    /// let cause: Report<_, Cloneable> = report!("Database is offline").into_cloneable();
    /// let users: Report<&str> = cause.clone().context("Failed to load users");
    /// let orders: Report<&str> = cause.context("Failed to load orders");
    /// # assert!(users.to_string().contains("Database is offline"));
    /// # assert!(orders.to_string().contains("Database is offline"));
    /// ```
    #[must_use]
    pub fn into_cloneable(self) -> Report<C, Cloneable, T> {
        let raw = self.into_raw();

        // SAFETY:
        // 1. This is guaranteed by the invariants of `self`.
        // 2. `O=Cloneable`, so this is trivially true.
        // 3. This is guaranteed by the invariants of `self`.
        // 4. This is guaranteed by the invariants of `self`.
        // 5. `O=Cloneable`, so this is trivially true.
        // 6. If the ownership of `self` is already `Cloneable`, then this is guaranteed
        //    by the invariants of `self`. If the ownership of `self` is `Mutable`, then
        //    the invariants of `self` guarantee that we are the only owner and we are
        //    consuming `self` in this method, so there are no other owners.
        // 7. This is guaranteed by the invariants of `self`.
        // 8. This is guaranteed by the invariants of `self`.
        unsafe { Report::<C, Cloneable, T>::from_raw(raw) }
    }

    /// Converts the thread safety to [`Local`].
    ///
    /// After this, you can add values that are not `Send + Sync` to the report,
    /// but it can no longer be sent to another thread. This cannot be reversed.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::rc::Rc;
    ///
    /// use rootcause::prelude::*;
    ///
    /// let file_name: Rc<str> = Rc::from("settings.toml");
    /// let report: Report<_, _, markers::Local> = report!("Disk full")
    ///     .into_local()
    ///     .attach(file_name);
    /// assert!(report.to_string().contains("settings.toml"));
    /// ```
    #[must_use]
    pub fn into_local(self) -> Report<C, O, Local> {
        let raw = self.into_raw();

        // SAFETY:
        // 1. This is guaranteed by the invariants of this type.
        // 2. This is guaranteed by the invariants of this type.
        // 3. `T=Local`, so this is trivially upheld.
        // 4. This is guaranteed by the invariants of this type.
        // 5. This is guaranteed by the invariants of this type.
        // 6. This is guaranteed by the invariants of this type.
        // 7. This is guaranteed by the invariants of this type.
        // 8. `T=Local`, so this is trivially true.
        unsafe { Report::<C, O, Local>::from_raw(raw) }
    }

    /// Converts the ownership to [`Mutable`] if there are no other references
    /// to the report.
    ///
    /// Otherwise, the report is returned unchanged as an `Err`.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{markers::Cloneable, prelude::*};
    ///
    /// let report: Report<_, Cloneable> = report!("Disk full").into_cloneable();
    /// let clone = report.clone();
    /// let report: Report<_, Cloneable> = report.try_into_mutable().unwrap_err();
    ///
    /// drop(clone);
    /// assert!(report.try_into_mutable().is_ok());
    /// ```
    pub fn try_into_mutable(self) -> Result<Report<C, Mutable, T>, Report<C, O, T>> {
        if self.as_raw_ref().is_unique() {
            let raw = self.into_raw();

            // SAFETY:
            // 1. This is guaranteed by the invariants of this type.
            // 2. `O=Mutable`, so this is trivially true.
            // 3. This is guaranteed by the invariants of this type.
            // 4. This is guaranteed by the invariants of this type.
            // 5. We just checked that this is the only reference, and we are taking ownership
            //    of `self`, so we are the unique owner. Since `is_unique` synchronizes with
            //    the dropping of other references, all earlier accesses through them
            //    happen-before any access through the returned report.
            // 6. `O=Mutable`, so this is trivially upheld.
            // 7. This is guaranteed by the invariants of this type.
            // 8. This is guaranteed by the invariants of this type.
            let report = unsafe { Report::<C, Mutable, T>::from_raw(raw) };
            Ok(report)
        } else {
            Err(self)
        }
    }

    pub(crate) fn as_uncloneable_ref(&self) -> ReportRef<'_, C, Uncloneable, T> {
        let raw = self.as_raw_ref();

        // SAFETY:
        // 1. This is guaranteed by the invariants of this type.
        // 2. `O=Uncloneable`, so this is trivially true.
        // 3. This is guaranteed by the invariants of this type.
        // 4. This is guaranteed by the invariants of this type.
        // 5. `O=Uncloneable`, so this is trivially true.
        // 6. This is guaranteed by the invariants of this type.
        // 7. This is guaranteed by the invariants of this type.
        unsafe {
            // @add-unsafe-context: markers::ReportOwnershipMarker
            ReportRef::<C, Uncloneable, T>::from_raw(raw)
        }
    }

    /// Returns a [`ReportRef`] that borrows the report.
    ///
    /// The reference is [`Cloneable`] if the report is, and otherwise
    /// [`Uncloneable`](crate::markers::Uncloneable). See [`ReportRef`] for an
    /// example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn as_ref(&self) -> ReportRef<'_, C, O::RefMarker, T>
    where
        O: markers::ReportOwnershipMarker,
    {
        let raw = self.as_raw_ref();

        // SAFETY:
        // 1. This is guaranteed by the invariants of this type.
        // 2. If the ownership of `self` is `Mutable`, then the `O=Uncloneable`, which
        //    means that this is trivially true. On the other hand, if the ownership of
        //    `self` is `Cloneable`, then the `O=Cloneable`, which is also trivially
        //    true.
        // 3. This is guaranteed by the invariants of this type.
        // 4. This is guaranteed by the invariants of this type.
        // 5. If the ownership of `self` is `Mutable`, then the `O=Uncloneable`, which
        //    means that this is trivially true. On the other hand, if the ownership of
        //    `self` is `Cloneable`, then the `O=Cloneable`. However in that case, the
        //    invariants of this type guarantee that all references are compatible.
        // 6. This is guaranteed by the invariants of this type.
        // 7. This is guaranteed by the invariants of this type.
        unsafe {
            // @add-unsafe-context: markers::ReportOwnershipMarker
            ReportRef::<C, O::RefMarker, T>::from_raw(raw)
        }
    }

    /// Iterates over this report and all of its descendants.
    ///
    /// See [`ReportIter`] for the order. The returned references are
    /// [`Cloneable`] if this report is, and otherwise
    /// [`Uncloneable`](crate::markers::Uncloneable).
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// let report: Report<&str> = report!("Connection refused").context("Failed to load user");
    /// let one_line: Vec<String> = report
    ///     .iter_reports()
    ///     .map(|report| report.format_current_context().to_string())
    ///     .collect();
    /// assert_eq!(one_line.join(": "), "Failed to load user: Connection refused");
    /// ```
    pub fn iter_reports(&self) -> ReportIter<'_, O::RefMarker, T>
    where
        O: markers::ReportOwnershipMarker,
    {
        self.as_ref().iter_reports()
    }

    /// Iterates over all descendants of this report.
    ///
    /// See [`ReportIter`] for the order. The returned references are always
    /// [`Cloneable`], even if this report is [`Mutable`].
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{markers::{Cloneable, Dynamic}, prelude::*};
    ///
    /// let report: Report<&str> = report!("Connection refused").context("Failed to load user");
    /// // Keeps the last descendant, without keeping the whole report
    /// let cause: Option<Report<Dynamic, Cloneable>> =
    ///     report.iter_sub_reports().last().map(|report| report.clone_arc());
    /// drop(report);
    /// assert_eq!(cause.unwrap().format_current_context().to_string(), "Connection refused");
    /// ```
    pub fn iter_sub_reports(&self) -> ReportIter<'_, Cloneable, T>
    where
        O: markers::ReportOwnershipMarker,
    {
        self.as_uncloneable_ref().iter_sub_reports()
    }

    /// Returns the [`TypeId`] of the context.
    ///
    /// This is the type of the actual context, also when the context type of
    /// the report is [`Dynamic`].
    ///
    /// # Examples
    ///
    /// ```
    /// use std::{any::TypeId, collections::HashMap, num::ParseIntError};
    ///
    /// use rootcause::prelude::*;
    ///
    /// # let reports: Vec<Report> = vec![
    /// #     report!("http".parse::<u16>().unwrap_err()).into_dynamic(),
    /// #     report!("ssh".parse::<u16>().unwrap_err()).into_dynamic(),
    /// #     report!("maybe".parse::<bool>().unwrap_err()).into_dynamic(),
    /// # ];
    /// // Count the errors of each type
    /// let mut counts: HashMap<TypeId, usize> = HashMap::new();
    /// for report in &reports {
    ///     *counts.entry(report.current_context_type_id()).or_default() += 1;
    /// }
    /// assert_eq!(counts[&TypeId::of::<ParseIntError>()], 2);
    /// ```
    #[must_use]
    pub fn current_context_type_id(&self) -> TypeId {
        self.as_uncloneable_ref().current_context_type_id()
    }

    /// Returns the name of the type of the context, as returned by
    /// [`core::any::type_name`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn current_context_type_name(&self) -> &'static str {
        self.as_uncloneable_ref().current_context_type_name()
    }

    /// Returns the [`TypeId`] of the [handler](crate::handlers) that formats
    /// the context.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::any::TypeId;
    ///
    /// use rootcause::prelude::*;
    ///
    /// let report: Report<&str> = Report::new_custom::<handlers::Debug>("Disk full");
    /// assert_eq!(report.current_context_handler_type_id(), TypeId::of::<handlers::Debug>());
    /// ```
    #[must_use]
    pub fn current_context_handler_type_id(&self) -> TypeId {
        self.as_uncloneable_ref().current_context_handler_type_id()
    }

    /// Returns the context as a [`&dyn Any`](Any).
    ///
    /// This is available for all context types, including [`Dynamic`].
    ///
    /// # Examples
    ///
    /// ```
    /// use std::io;
    ///
    /// use rootcause::prelude::*;
    ///
    /// // `downcast_current_context` is only available for `Dynamic` reports
    /// fn is_io_error<C: ?Sized>(report: &Report<C>) -> bool {
    ///     report.current_context_as_any().is::<io::Error>()
    /// }
    ///
    /// let report: Report<io::Error> = report!(io::Error::from(io::ErrorKind::NotFound));
    /// assert!(is_io_error(&report));
    /// assert!(is_io_error(&report.into_dynamic()));
    /// ```
    #[must_use]
    pub fn current_context_as_any(&self) -> &(dyn Any + 'static) {
        self.as_uncloneable_ref().current_context_as_any()
    }

    /// Returns the [`source`](core::error::Error::source) of the context.
    ///
    /// This is always `None` if the [handler](crate::handlers) of the context
    /// does not support sources. Of the handlers in the [`handlers`] module,
    /// only [`handlers::Error`] does.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::io;
    ///
    /// use rootcause::prelude::*;
    ///
    /// #[derive(Debug, thiserror::Error)]
    /// #[error("Failed to save settings")]
    /// struct SaveError(#[source] io::Error);
    ///
    /// let error = SaveError(io::Error::from(io::ErrorKind::StorageFull));
    /// let report: Report<SaveError> = report!(error);
    /// assert!(report.current_context_error_source().unwrap().is::<io::Error>());
    /// ```
    #[must_use]
    pub fn current_context_error_source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        self.as_uncloneable_ref().current_context_error_source()
    }

    /// Formats only the context, without attachments and children.
    ///
    /// This uses the installed [context
    /// formatters](crate::hooks::context_formatter).
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// let report: Report = report!("Disk full").attach("path: /tmp");
    /// assert_eq!(report.format_current_context().to_string(), "Disk full");
    /// ```
    #[must_use]
    pub fn format_current_context(&self) -> impl core::fmt::Display + core::fmt::Debug {
        self.as_uncloneable_ref().format_current_context()
    }

    /// Like [`Report::format_current_context`], but ignores the installed
    /// [context formatters](crate::hooks::context_formatter) and always uses
    /// the [handler](crate::handlers) of the context.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn format_current_context_unhooked(&self) -> impl core::fmt::Display + core::fmt::Debug {
        self.as_uncloneable_ref().format_current_context_unhooked()
    }

    /// Formats the report with the given formatter, instead of the installed
    /// one.
    ///
    /// The formatter can still use the installed context and attachment
    /// formatters.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{hooks::builtin_hooks::report_formatter::DefaultReportFormatter, prelude::*};
    ///
    /// let report: Report<&str> = report!("Connection refused").context("Failed to load user");
    /// // For a terminal or log file that does not support Unicode
    /// let output: String = report.format_with(&DefaultReportFormatter::ASCII).to_string();
    /// assert!(output.is_ascii());
    /// ```
    #[must_use]
    pub fn format_with<H>(&self, hook: &H) -> impl core::fmt::Display + core::fmt::Debug
    where
        H: crate::hooks::report_formatter::ReportFormatter,
    {
        self.as_uncloneable_ref().format_with(hook)
    }

    /// Returns how the context should be formatted, when the report itself is
    /// formatted with the given function.
    ///
    /// This is meant for implementing a
    /// [`ReportFormatter`](crate::hooks::report_formatter::ReportFormatter). It
    /// uses the installed [context
    /// formatters](crate::hooks::context_formatter).
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn preferred_context_formatting_style(
        &self,
        report_formatting_function: FormattingFunction,
    ) -> ContextFormattingStyle {
        let report: ReportRef<'_, Dynamic, Uncloneable, Local> = self
            .as_uncloneable_ref()
            .into_dynamic()
            .into_uncloneable()
            .into_local();
        crate::hooks::context_formatter::get_preferred_context_formatting_style(
            report,
            report_formatting_function,
        )
    }

    /// Like [`Report::preferred_context_formatting_style`], but ignores the
    /// installed [context formatters](crate::hooks::context_formatter) and
    /// always uses the [handler](crate::handlers) of the context.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn preferred_context_formatting_style_unhooked(
        &self,
        report_formatting_function: FormattingFunction,
    ) -> ContextFormattingStyle {
        self.as_uncloneable_ref()
            .preferred_context_formatting_style_unhooked(report_formatting_function)
    }

    /// Returns the number of owned [`Report`]s that share this allocation.
    ///
    /// This is always 1 for a [`Mutable`] report.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// let report = report!("Disk full").into_cloneable();
    /// assert_eq!(report.strong_count(), 1);
    ///
    /// let clone = report.clone();
    /// assert_eq!(report.strong_count(), 2);
    /// ```
    #[must_use]
    pub fn strong_count(&self) -> usize {
        self.as_uncloneable_ref().strong_count()
    }
}

impl<C: Sized, O, T> Report<C, O, T> {
    /// Returns a reference to the context.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::num::{IntErrorKind, ParseIntError};
    ///
    /// use rootcause::prelude::*;
    ///
    /// let report: Report<ParseIntError> = report!("".parse::<u16>().unwrap_err());
    /// let is_empty: bool = report.current_context().kind() == &IntErrorKind::Empty;
    /// assert!(is_empty);
    /// ```
    #[must_use]
    pub fn current_context(&self) -> &C {
        self.as_uncloneable_ref().current_context()
    }
}

impl<O, T> Report<Dynamic, O, T> {
    /// Returns a reference to the context if it is of type `C`.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::{num::ParseIntError, str::ParseBoolError};
    ///
    /// use rootcause::prelude::*;
    ///
    /// let error: ParseIntError = "http".parse::<u16>().unwrap_err();
    /// let report: Report = report!(error).into_dynamic();
    /// assert!(report.downcast_current_context::<ParseIntError>().is_some());
    /// assert!(report.downcast_current_context::<ParseBoolError>().is_none());
    /// ```
    #[must_use]
    pub fn downcast_current_context<C>(&self) -> Option<&C>
    where
        C: Sized + 'static,
    {
        self.as_uncloneable_ref().downcast_current_context()
    }

    /// Like [`Report::downcast_current_context`], but does not check the type.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The current context is of type `C`. You can check this with
    ///    [`Report::current_context_type_id`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub unsafe fn downcast_current_context_unchecked<C>(&self) -> &C
    where
        C: Sized + 'static,
    {
        let report = self.as_uncloneable_ref();

        // SAFETY:
        // 1. Guaranteed by the caller
        unsafe { report.downcast_current_context_unchecked() }
    }

    /// Converts the context type from [`Dynamic`] to `C`, if the context is of
    /// that type.
    ///
    /// Otherwise, the report is returned unchanged as an `Err`.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::{num::ParseIntError, str::ParseBoolError};
    ///
    /// use rootcause::prelude::*;
    ///
    /// let error: ParseIntError = "12a".parse::<u32>().unwrap_err();
    /// let report: Report = report!(error).into_dynamic();
    /// let report: Report = report.downcast_report::<ParseBoolError>().unwrap_err();
    ///
    /// let report: Report<ParseIntError> = report.downcast_report().unwrap();
    /// let error: ParseIntError = report.into_current_context();
    /// # assert_eq!(error.to_string(), "invalid digit found in string");
    /// ```
    pub fn downcast_report<C>(self) -> Result<Report<C, O, T>, Self>
    where
        C: Sized + 'static,
    {
        if TypeId::of::<C>() == self.current_context_type_id() {
            // SAFETY:
            // 1. We just checked that the type IDs match.
            let report = unsafe { self.downcast_report_unchecked() };

            Ok(report)
        } else {
            Err(self)
        }
    }

    /// Like [`Report::downcast_report`], but does not check the type.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The current context is of type `C`. You can check this with
    ///    [`Report::current_context_type_id`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub unsafe fn downcast_report_unchecked<C>(self) -> Report<C, O, T>
    where
        C: Sized + 'static,
    {
        let raw = self.into_raw();

        // SAFETY:
        // 1. `C` is bounded by `Sized` in the function signature.
        // 2. This is guaranteed by the invariants of this type.
        // 3. This is guaranteed by the invariants of this type.
        // 4. Guaranteed by the caller
        // 5. This is guaranteed by the invariants of this type.
        // 6. This is guaranteed by the invariants of this type.
        // 7. This is guaranteed by the invariants of this type.
        // 8. This is guaranteed by the invariants of this type.
        unsafe { Report::from_raw(raw) }
    }

    /// Iterates over the contexts of type `D` in this report and all of its
    /// descendants.
    ///
    /// See [`ReportIter`] for the order.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// #[derive(Debug)]
    /// struct HttpError {
    ///     status: u16,
    /// }
    /// # impl std::fmt::Display for HttpError {
    /// #     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    /// #         write!(f, "status {}", self.status)
    /// #     }
    /// # }
    ///
    /// let report: Report = report!(HttpError { status: 503 })
    ///     .context("Failed to load user")
    ///     .into_dynamic();
    /// let should_retry: bool = report
    ///     .iter_downcast_context::<HttpError>()
    ///     .any(|error| error.status == 503);
    /// assert!(should_retry);
    /// ```
    pub fn iter_downcast_context<D>(&self) -> DowncastIterator<'_, D, O::RefMarker, T>
    where
        O: ReportOwnershipMarker,
        D: 'static,
    {
        DowncastIterator {
            iter: self.iter_reports(),
            _phantom: PhantomData,
        }
    }
}

impl<C: Sized + Send + Sync> Report<C, Mutable, SendSync> {
    /// Like [`Report::new`], but always creates a [`SendSync`] report.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    #[must_use]
    pub fn new_sendsync(context: C) -> Self
    where
        C: core::error::Error,
    {
        Self::new(context)
    }

    /// Like [`Report::new_custom`], but always creates a [`SendSync`] report.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    #[must_use]
    pub fn new_sendsync_custom<H>(context: C) -> Self
    where
        H: ContextHandler<C>,
    {
        Self::new_custom::<H>(context)
    }
}

impl<C: Sized> Report<C, Mutable, Local> {
    /// Like [`Report::new`], but always creates a [`Local`] report.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    #[must_use]
    pub fn new_local(context: C) -> Self
    where
        C: core::error::Error,
    {
        Self::new(context)
    }

    /// Like [`Report::new_custom`], but always creates a [`Local`] report.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    #[must_use]
    pub fn new_local_custom<H>(context: C) -> Self
    where
        H: ContextHandler<C>,
    {
        Self::new_custom::<H>(context)
    }
}

impl<C: ?Sized, O> Report<C, O, SendSync> {
    /// Returns the report as an [`Error`](core::error::Error) trait object.
    ///
    /// It is formatted in the same way as the report. Its
    /// [`source`](core::error::Error::source) is always `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::error::Error;
    ///
    /// use rootcause::prelude::*;
    ///
    /// // A function from a library that does not know about reports
    /// fn log(error: &dyn Error) {
    ///     eprintln!("{error}");
    /// }
    ///
    /// let report: Report = report!("Connection refused");
    /// log(report.as_dyn_error());
    /// ```
    pub fn as_dyn_error(&self) -> &(dyn core::error::Error + Send + Sync + 'static) {
        ErrorNoSourceWrapper::new(self)
    }
}

impl<C: ?Sized, O> Report<C, O, Local> {
    /// Like [`Report::as_dyn_error`](crate::Report::as_dyn_error), but the
    /// trait object is not `Send + Sync`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn as_dyn_error(&self) -> &(dyn core::error::Error + 'static) {
        ErrorNoSourceWrapper::new(self)
    }
}

// SAFETY: The `SendSync` marker indicates that all objects in the report are
// `Send`+`Sync`. Therefore it is safe to implement `Send`+`Sync` for the report
// itself.
unsafe impl<C: ?Sized, O> Send for Report<C, O, SendSync> {}

// SAFETY: The `SendSync` marker indicates that all objects in the report are
// `Send`+`Sync`. Therefore it is safe to implement `Send`+`Sync` for the report
// itself.
unsafe impl<C: ?Sized, O> Sync for Report<C, O, SendSync> {}

impl<C: Sized, T> From<C> for Report<C, Mutable, T>
where
    C: markers::ObjectMarkerFor<T> + core::error::Error,
{
    #[track_caller]
    fn from(context: C) -> Self {
        Report::new(context)
    }
}

impl<C: Sized, T> From<C> for Report<C, Cloneable, T>
where
    C: markers::ObjectMarkerFor<T> + core::error::Error,
{
    #[track_caller]
    fn from(context: C) -> Self {
        Report::new(context).into_cloneable()
    }
}

impl<C: Sized, T> From<C> for Report<Dynamic, Mutable, T>
where
    C: markers::ObjectMarkerFor<T> + core::error::Error,
{
    #[track_caller]
    fn from(context: C) -> Self {
        Report::new(context).into_dynamic()
    }
}

impl<C: Sized, T> From<C> for Report<Dynamic, Cloneable, T>
where
    C: markers::ObjectMarkerFor<T> + core::error::Error,
{
    #[track_caller]
    fn from(context: C) -> Self {
        Report::new(context).into_dynamic().into_cloneable()
    }
}

impl<C: ?Sized, T> Clone for Report<C, Cloneable, T> {
    fn clone(&self) -> Self {
        self.as_ref().clone_arc()
    }
}

impl<C: ?Sized, O, T> core::fmt::Display for Report<C, O, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(&self.as_uncloneable_ref(), f)
    }
}

impl<C: ?Sized, O, T> core::fmt::Debug for Report<C, O, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(&self.as_uncloneable_ref(), f)
    }
}

impl<C: ?Sized, O> AsRef<dyn core::error::Error + Send + Sync> for Report<C, O, SendSync> {
    fn as_ref(&self) -> &(dyn core::error::Error + Send + Sync + 'static) {
        ErrorNoSourceWrapper::new(self)
    }
}

impl<C: ?Sized, O> AsRef<dyn core::error::Error> for Report<C, O, Local> {
    fn as_ref(&self) -> &(dyn core::error::Error + 'static) {
        ErrorNoSourceWrapper::new(self)
    }
}

impl<C: ?Sized, O, T> Unpin for Report<C, O, T> {}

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
            impl<$($param),*> From<Report<$context1, $ownership1, $thread_safety1>> for Report<$context2, $ownership2, $thread_safety2>
             {
                #[track_caller]
                fn from(report: Report<$context1, $ownership1, $thread_safety1>) -> Self {
                    report
                        $(.$op())*
                }
            }
        )*
    };
}

from_impls!(
    <C>: C => C, Mutable => Mutable, SendSync => Local, [into_local],
    <C>: C => C, Mutable => Cloneable, SendSync => SendSync, [into_cloneable],
    <C>: C => C, Mutable => Cloneable, SendSync => Local, [into_cloneable, into_local],
    <C>: C => C, Mutable => Cloneable, Local => Local, [into_cloneable],
    <C>: C => C, Cloneable => Cloneable, SendSync => Local, [into_local],
    <C>: C => Dynamic, Mutable => Mutable, SendSync => SendSync, [into_dynamic],
    <C>: C => Dynamic, Mutable => Mutable, SendSync => Local, [into_dynamic, into_local],
    <C>: C => Dynamic, Mutable => Mutable, Local => Local, [into_dynamic],
    <C>: C => Dynamic, Mutable => Cloneable, SendSync => SendSync, [into_dynamic, into_cloneable],
    <C>: C => Dynamic, Mutable => Cloneable, SendSync => Local, [into_dynamic, into_cloneable, into_local],
    <C>: C => Dynamic, Mutable => Cloneable, Local => Local, [into_dynamic, into_cloneable],
    <C>: C => Dynamic, Cloneable => Cloneable, SendSync => SendSync, [into_dynamic, into_cloneable],
    <C>: C => Dynamic, Cloneable => Cloneable, SendSync => Local, [into_dynamic, into_cloneable, into_local],
    <C>: C => Dynamic, Cloneable => Cloneable, Local => Local, [into_dynamic, into_cloneable],
    <>:  Dynamic => Dynamic, Mutable => Mutable, SendSync => Local, [into_local],
    <>:  Dynamic => Dynamic, Mutable => Cloneable, SendSync => SendSync, [into_cloneable],
    <>:  Dynamic => Dynamic, Mutable => Cloneable, SendSync => Local, [into_cloneable, into_local],
    <>:  Dynamic => Dynamic, Mutable => Cloneable, Local => Local, [into_cloneable],
    <>:  Dynamic => Dynamic, Cloneable => Cloneable, SendSync => Local, [into_local],
);

#[cfg(test)]
mod tests {
    use alloc::string::String;

    use super::*;

    #[allow(dead_code)]
    struct NonSend(*const ());
    static_assertions::assert_not_impl_any!(NonSend: Send, Sync);

    #[test]
    fn test_report_send_sync() {
        static_assertions::assert_impl_all!(Report<(), Mutable, SendSync>: Send, Sync);
        static_assertions::assert_impl_all!(Report<(), Cloneable, SendSync>: Send, Sync);
        static_assertions::assert_impl_all!(Report<String, Mutable, SendSync>: Send, Sync);
        static_assertions::assert_impl_all!(Report<String, Cloneable, SendSync>: Send, Sync);
        static_assertions::assert_impl_all!(Report<NonSend, Mutable, SendSync>: Send, Sync); // This still makes sense, since you won't actually be able to construct this report
        static_assertions::assert_impl_all!(Report<NonSend, Cloneable, SendSync>: Send, Sync);
        static_assertions::assert_impl_all!(Report<Dynamic, Mutable, SendSync>: Send, Sync);
        static_assertions::assert_impl_all!(Report<Dynamic, Cloneable, SendSync>: Send, Sync);

        static_assertions::assert_not_impl_any!(Report<(), Mutable, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(Report<(), Cloneable, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(Report<String, Mutable, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(Report<String, Cloneable, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(Report<NonSend, Mutable, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(Report<NonSend, Cloneable, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(Report<Dynamic, Mutable, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(Report<Dynamic, Cloneable, Local>: Send, Sync);
    }

    #[test]
    fn test_report_unpin() {
        static_assertions::assert_impl_all!(Report<(), Mutable, SendSync>: Unpin);
        static_assertions::assert_impl_all!(Report<(), Cloneable, SendSync>: Unpin);
        static_assertions::assert_impl_all!(Report<String, Mutable, SendSync>: Unpin);
        static_assertions::assert_impl_all!(Report<String, Cloneable, SendSync>: Unpin);
        static_assertions::assert_impl_all!(Report<NonSend, Mutable, SendSync>: Unpin); // This still makes sense, since you won't actually be able to construct this report
        static_assertions::assert_impl_all!(Report<NonSend, Cloneable, SendSync>: Unpin);
        static_assertions::assert_impl_all!(Report<Dynamic, Mutable, SendSync>: Unpin);
        static_assertions::assert_impl_all!(Report<Dynamic, Cloneable, SendSync>: Unpin);

        static_assertions::assert_impl_all!(Report<(), Mutable, Local>: Unpin);
        static_assertions::assert_impl_all!(Report<(), Cloneable, Local>: Unpin);
        static_assertions::assert_impl_all!(Report<String, Mutable, Local>: Unpin);
        static_assertions::assert_impl_all!(Report<String, Cloneable, Local>: Unpin);
        static_assertions::assert_impl_all!(Report<NonSend, Mutable, Local>: Unpin);
        static_assertions::assert_impl_all!(Report<NonSend, Cloneable, Local>: Unpin);
        static_assertions::assert_impl_all!(Report<Dynamic, Mutable, Local>: Unpin);
        static_assertions::assert_impl_all!(Report<Dynamic, Cloneable, Local>: Unpin);
    }

    #[test]
    fn test_report_copy_clone() {
        static_assertions::assert_not_impl_any!(Report<(), Mutable, SendSync>: Copy, Clone);
        static_assertions::assert_not_impl_any!(Report<(), Mutable, Local>: Copy, Clone);
        static_assertions::assert_not_impl_any!(Report<String, Mutable, SendSync>: Copy, Clone);
        static_assertions::assert_not_impl_any!(Report<String, Mutable, Local>: Copy, Clone);
        static_assertions::assert_not_impl_any!(Report<NonSend, Mutable, SendSync>: Copy, Clone);
        static_assertions::assert_not_impl_any!(Report<NonSend, Mutable, Local>: Copy, Clone);
        static_assertions::assert_not_impl_any!(Report<Dynamic, Mutable, SendSync>: Copy, Clone);
        static_assertions::assert_not_impl_any!(Report<Dynamic, Mutable, Local>: Copy, Clone);

        static_assertions::assert_impl_all!(Report<(), Cloneable, SendSync>: Clone);
        static_assertions::assert_impl_all!(Report<(), Cloneable, Local>: Clone);
        static_assertions::assert_impl_all!(Report<String, Cloneable, SendSync>: Clone);
        static_assertions::assert_impl_all!(Report<String, Cloneable, Local>: Clone);
        static_assertions::assert_impl_all!(Report<NonSend, Cloneable, SendSync>: Clone);
        static_assertions::assert_impl_all!(Report<NonSend, Cloneable, Local>: Clone);
        static_assertions::assert_impl_all!(Report<Dynamic, Cloneable, SendSync>: Clone);
        static_assertions::assert_impl_all!(Report<Dynamic, Cloneable, Local>: Clone);

        static_assertions::assert_not_impl_any!(Report<(), Cloneable, SendSync>: Copy);
        static_assertions::assert_not_impl_any!(Report<(), Cloneable, Local>: Copy);
        static_assertions::assert_not_impl_any!(Report<String, Cloneable, SendSync>: Copy);
        static_assertions::assert_not_impl_any!(Report<String, Cloneable, Local>: Copy);
        static_assertions::assert_not_impl_any!(Report<NonSend, Cloneable, SendSync>: Copy);
        static_assertions::assert_not_impl_any!(Report<NonSend, Cloneable, Local>: Copy);
        static_assertions::assert_not_impl_any!(Report<Dynamic, Cloneable, SendSync>: Copy);
        static_assertions::assert_not_impl_any!(Report<Dynamic, Cloneable, Local>: Copy);
    }
}
