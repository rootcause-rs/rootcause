use core::any::{Any, TypeId};

use rootcause_internals::handlers::{ContextFormattingStyle, FormattingFunction};

use crate::{
    ReportIter, ReportRef, handlers,
    markers::{self, Cloneable, Dynamic, Local, SendSync, Uncloneable},
    report_attachment::ReportAttachment,
    report_attachments::ReportAttachments,
    report_collection::ReportCollection,
    util::{ErrorNoSourceWrapper, format_helper},
};

/// FIXME: Once rust-lang/rust#132922 gets resolved, we can make the `raw` field
/// an unsafe field and remove this module.
mod limit_field_access {
    use core::marker::PhantomData;

    use rootcause_internals::{RawReportMut, RawReportRef};

    use crate::markers::{Dynamic, SendSync};

    /// A mutable reference to a [`Report`].
    ///
    /// It is created with [`Report::as_mut`], and can be used to modify the
    /// context, attachments and children of the report. It is always the only
    /// reference to the report, so it has no ownership parameter.
    ///
    /// The methods named `into_*`, `attach*` and `downcast_report*` consume the
    /// [`ReportMut`], and return a reference with the full lifetime `'a`. Use
    /// [`ReportMut::as_mut`] to keep the original when you call one of them.
    ///
    /// The thread safety cannot be converted, because a [`Local`] reference
    /// could be used to add values that are not `Send + Sync` to a [`SendSync`]
    /// report.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::io;
    ///
    /// use rootcause::{ReportMut, prelude::*};
    ///
    /// fn add_hint(mut report: ReportMut<'_>) {
    ///     let error: Option<&io::Error> = report.downcast_current_context();
    ///     if error.is_some_and(|error| error.kind() == io::ErrorKind::PermissionDenied) {
    ///         report.attachments_mut().push("hint: try running with sudo".into());
    ///     }
    /// }
    ///
    /// let error = io::Error::from(io::ErrorKind::PermissionDenied);
    /// let mut report: Report = report!(error).into_dynamic();
    /// add_hint(report.as_mut());
    /// assert!(report.to_string().contains("hint: try running with sudo"));
    /// ```
    ///
    /// [`Report`]: crate::Report
    /// [`Report::as_mut`]: crate::Report::as_mut
    /// [`SendSync`]: crate::markers::SendSync
    /// [`Local`]: crate::markers::Local
    //
    // # Safety invariants
    //
    // This reference behaves like a `&'a mut Report<C, Mutable, T>` for some unknown
    // `C` and upholds the usual safety invariants of mutable references:
    //
    // 1. The pointee is properly initialized for the entire lifetime `'a`.
    // 2. The pointee is not aliased for the entire lifetime `'a`.
    // 3. Like a `&'a mut T`, it is possible to reborrow this reference to a shorter lifetime. The
    //    borrow checker will ensure that original longer lifetime is not used while the shorter
    //    lifetime exists.
    #[repr(transparent)]
    pub struct ReportMut<'a, Context: ?Sized + 'static = Dynamic, ThreadSafety: 'static = SendSync> {
        /// # Safety
        ///
        /// The following safety invariants are guaranteed to be upheld as long
        /// as this struct exists and must be continue to be upheld as
        /// long as the inner `RawReportMut` exists:
        ///
        /// 1. `C` must either be a type bounded by `Sized`, or `Dynamic`.
        /// 2. `T` must either be `SendSync` or `Local`.
        /// 3. If `C` is a `Sized` type: The context embedded in the report must
        ///    be of type `C`
        /// 4. The strong count of the underlying `triomphe::Arc` is exactly 1.
        /// 5. All references to any sub-reports of this report are compatible
        ///    with shared ownership. Specifically there are no references with
        ///    an assumption that the strong_count is `1`.
        /// 7. If `T = SendSync`: All contexts and attachments in the report and
        ///    all sub-reports must be `Send+Sync`
        /// 8. If `T = Local`: No other references to this report are allowed to
        ///    have `T = SendSync`
        raw: RawReportMut<'a>,
        _context: PhantomData<fn(Context) -> Context>,
        _thread_safety: PhantomData<ThreadSafety>,
    }

    impl<'a, C: ?Sized, T> ReportMut<'a, C, T> {
        /// Creates a new Report from a raw report
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. `C` must either be a type bounded by `Sized`, or `Dynamic`.
        /// 2. `T` must either be `SendSync` or `Local`.
        /// 3. If `C` is a `Sized` type: The context embedded in the report must
        ///    be of type `C`
        /// 4. The strong count of the underlying `triomphe::Arc` is exactly 1.
        /// 5. All references to any sub-reports of this report are compatible
        ///    with shared ownership. Specifically there are no references with
        ///    an assumption that the strong_count is `1`.
        /// 6. If `T = SendSync`: All contexts and attachments in the report and
        ///    all sub-reports must be `Send+Sync`
        /// 7. If `T = Local`: No other references to this report are allowed to
        ///    have `T = SendSync`
        #[must_use]
        pub(crate) unsafe fn from_raw(raw: RawReportMut<'a>) -> Self {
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
                _thread_safety: PhantomData,
            }
        }

        /// Creates a raw reference to the underlying report.
        #[must_use]
        pub(crate) fn as_raw_ref<'b>(&'b self) -> RawReportRef<'b> {
            // SAFETY: We need to uphold the safety invariants of the raw field:
            // 1. Upheld as the type parameters do not change.
            // 2. Upheld as the type parameters do not change.
            // 3. No mutation of the context occurs through the returned `RawReportRef`
            // 4. The only way to break this would be to call `RawReportRef::clone_arc`, but
            //    that method has a `safety` requirement that the caller must ensure that no
            //    owners exist which are incompatible with shared ownership. Since `self` is
            //    incompatible with shared ownership when `O=Mutable`, this cannot happen.
            // 5. Upheld, as this does not create any such references.
            // 6. No mutation of the report occurs through the returned `RawReportRef`
            // 7. Upheld, as this does not create any such references.
            let raw = &self.raw;

            raw.as_ref()
        }

        /// Consumes the [`ReportMut`] and returns the inner [`RawReportMut`].
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. If `T = SendSync`, no objects are added to the report through
        ///    this `RawReportMut` that are not `Send+Sync`
        #[must_use]
        pub(crate) unsafe fn into_raw_mut(self) -> RawReportMut<'a> {
            // SAFETY: We need to uphold the safety invariants of the raw field:
            // 1. Upheld as the type parameters do not change.
            // 2. Upheld as the type parameters do not change.
            // 3. While mutation of the context is possible through this reference, it is
            //    not possible to change the type of the context. Therefore this invariant
            //    is upheld.
            // 4. The only way to break this would be to call `RawReportRef::clone_arc`, but
            //    that method has a `safety` requirement that the caller must ensure that no
            //    owners exist which are incompatible with shared ownership. Since `self` is
            //    incompatible with shared ownership when `O=Mutable`, this cannot happen.
            // 5. We are not creating any such references here.
            // 6. Guaranteed by the caller
            // 7. Upheld, as this does not create any such references.

            self.raw
        }

        /// Creates a raw reference to the underlying report.
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. If `T = SendSync`, no objects are added to the report through
        ///    this `RawReportMut` that are not `Send+Sync`
        #[must_use]
        pub(crate) unsafe fn as_raw_mut<'b>(&'b mut self) -> RawReportMut<'b> {
            // SAFETY: We need to uphold the safety invariants of the raw field:
            // 1. Upheld as the type parameters do not change.
            // 2. Upheld as the type parameters do not change.
            // 3. While mutation of the context is possible through this reference, it is
            //    not possible to change the type of the context. Therefore this invariant
            //    is upheld.
            // 4. The only way to break this would be to call `RawReportRef::clone_arc`, but
            //    that method has a `safety` requirement that the caller must ensure that no
            //    owners exist which are incompatible with shared ownership. Since `self` is
            //    incompatible with shared ownership when `O=Mutable`, this cannot happen.
            // 5. Upheld, as this does not create any such references.
            // 6. Guaranteed by the caller
            // 7. Upheld, as this does not create any such references.
            let raw = &mut self.raw;

            raw.reborrow()
        }
    }

    // SAFETY: The [`Report`] we are referencing is [`Sync`] and [`Send`], thus by definition the reference itself is [`Send`]
    unsafe impl<'a, C: ?Sized> Send for ReportMut<'a, C, SendSync> {}

    // SAFETY: The [`Report`] we are referencing is [`Sync`] and [`ReportMut`] is [`Send`] then [`&ReportMut`] is also [`Send`],
    // which is the same as saying [`ReportMut`] is [`Sync`].
    unsafe impl<'a, C: ?Sized> Sync for ReportMut<'a, C, SendSync> {}
}
pub use limit_field_access::ReportMut;

impl<'a, C: Sized, T> ReportMut<'a, C, T> {
    /// Returns a reference to the context.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn current_context(&self) -> &C {
        self.as_ref().current_context()
    }

    /// Returns a mutable reference to the context.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{ReportMut, prelude::*};
    ///
    /// fn redact(mut report: ReportMut<'_, String>, secret: &str) {
    ///     let message: &mut String = report.current_context_mut();
    ///     *message = message.replace(secret, "[redacted]");
    ///     report.attachments_mut().push("The token was redacted".into());
    /// }
    ///
    /// let mut report: Report<String> = report!(String::from("Invalid token: abc123"));
    /// redact(report.as_mut(), "abc123");
    /// assert_eq!(report.current_context(), "Invalid token: [redacted]");
    /// ```
    #[must_use]
    pub fn current_context_mut(&mut self) -> &mut C {
        self.as_mut().into_current_context_mut()
    }

    /// Like [`ReportMut::current_context_mut`], but consumes the [`ReportMut`]
    /// and returns a reference with the lifetime `'a`.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{ReportMut, prelude::*};
    ///
    /// fn message<'a>(report: ReportMut<'a, String>) -> &'a mut String {
    ///     report.into_current_context_mut()
    /// }
    ///
    /// let mut report: Report<String> = report!(String::from("Connection closed"));
    /// message(report.as_mut()).push_str(" by the server");
    /// assert_eq!(report.current_context(), "Connection closed by the server");
    /// ```
    #[must_use]
    pub fn into_current_context_mut(self) -> &'a mut C {
        // SAFETY:
        // 1. We are not adding any objects
        let raw = unsafe { self.into_raw_mut() };

        // SAFETY:
        // 1. We know that `C` is a `Sized` type, so this is guaranteed by the
        //    invariants of this type.
        unsafe { raw.into_context_downcast_unchecked() }
    }
}

impl<'a, C: ?Sized, T> ReportMut<'a, C, T> {
    /// Returns the children.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn children(&self) -> &ReportCollection<Dynamic, T> {
        self.as_ref().children()
    }

    /// Returns a mutable reference to the children.
    ///
    /// See [`Report::children_mut`](crate::Report::children_mut) for an
    /// example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn children_mut(&mut self) -> &mut ReportCollection<Dynamic, T> {
        self.as_mut().into_children_mut()
    }

    /// Like [`ReportMut::children_mut`], but consumes the [`ReportMut`] and
    /// returns a reference with the lifetime `'a`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn into_children_mut(self) -> &'a mut ReportCollection<Dynamic, T> {
        // SAFETY:
        // 1. If `T=Local`, then this is trivially true. If `T=SendSync`, then we are
        //    not allowed to mutate the returned raw report in a way that adds
        //    non-`Send+Sync` objects. We do not mutate the report here and the
        //    invariants of the created `ReportCollection` guarantee that no such
        //    mutation can occur in the future either.
        let raw = unsafe { self.into_raw_mut() };

        // SAFETY:
        // 1. If `T=Local`: We know that no such references are allowed to exist, so
        //    this is trivially true. If `T=SendSync`, then these guarantees are upheld
        //    by the `&mut ReportCollection` we are creating.
        let raw_children = unsafe { raw.into_children_mut() };

        // SAFETY:
        // 1. Guaranteed by the invariants of this type.
        // 2. The invariants of this type guarantee that `T` is either `Local` or
        //    `SendSync`.
        // 3. `C=Dynamic`, so this is trivially true
        // 4. Guaranteed by the invariants of this type.
        // 5. Guaranteed by the invariants of this type.
        unsafe {
            // @add-unsafe-context: Dynamic
            ReportCollection::<Dynamic, T>::from_raw_mut(raw_children)
        }
    }

    /// Returns the attachments.
    ///
    /// See [`Report::attachments`](crate::Report::attachments) for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn attachments(&self) -> &ReportAttachments<T> {
        self.as_ref().attachments()
    }

    /// Returns a mutable reference to the attachments.
    ///
    /// See [`Report::attachments_mut`](crate::Report::attachments_mut) for an
    /// example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn attachments_mut(&mut self) -> &mut ReportAttachments<T> {
        self.as_mut().into_attachments_mut()
    }

    /// Adds an attachment to the report, and returns the reference.
    ///
    /// The attachment is formatted with [`handlers::Display`].
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// let mut report: Report = report!("Connection refused");
    /// report.as_mut().attach("host: db.example.com");
    /// assert!(report.to_string().contains("host: db.example.com"));
    /// ```
    pub fn attach<A>(mut self, attachment: A) -> Self
    where
        A: markers::ObjectMarkerFor<T> + core::fmt::Display + core::fmt::Debug,
    {
        self.attachments_mut()
            .push(ReportAttachment::new(attachment).into_dynamic());
        self
    }

    /// Like [`ReportMut::attach`], but uses the handler `H` to format the
    /// attachment.
    ///
    /// See
    /// [`ResultExt::attach_custom`](crate::prelude::ResultExt::attach_custom)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn attach_custom<H, A>(mut self, attachment: A) -> Self
    where
        A: markers::ObjectMarkerFor<T>,
        H: handlers::AttachmentHandler<A>,
    {
        self.attachments_mut()
            .push(ReportAttachment::new_custom::<H>(attachment).into_dynamic());
        self
    }

    /// Like [`ReportMut::attachments_mut`], but consumes the [`ReportMut`] and
    /// returns a reference with the lifetime `'a`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn into_attachments_mut(self) -> &'a mut ReportAttachments<T> {
        // SAFETY:
        // 1. If `T=Local`, then this is trivially true. If `T=SendSync`, then we are
        //    not allowed to mutate the returned raw report in a way that adds
        //    non-`Send+Sync` objects. We do not mutate the report here and the
        //    invariants of the created `ReportAttachments` guarantee that no such
        //    mutation can occur in the future either.
        let raw = unsafe { self.into_raw_mut() };

        // SAFETY:
        // 1. If `T=Local`: We know that no such references are allowed to exist, so
        //    this is trivially true. If `T=SendSync`, then these guarantees are upheld
        //    by the `&mut ReportAttachments` we are creating.
        let raw = unsafe { raw.into_attachments_mut() };

        // SAFETY:
        // 1. `T` is guaranteed to either be `Local` or `SendSync` by the invariants of
        //    this type.
        // 2. If `T=Local`, then this is trivially true. If `T = SendSync`, then this is
        //    guaranteed by the invariants of this type.
        unsafe { ReportAttachments::from_raw_mut(raw) }
    }

    /// Converts the context type to [`Dynamic`].
    ///
    /// Use [`ReportMut::downcast_report`] to convert the reference back.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn into_dynamic(self) -> ReportMut<'a, Dynamic, T> {
        // SAFETY:
        // 1. If `T=Local`, then this is trivially true. If `T=SendSync`, then we are
        //    not allowed to mutate the returned raw report in a way that adds
        //    non-`Send+Sync` objects. We do not mutate the report here and the
        //    invariants of the created `ReportMut` guarantee that no such mutation can
        //    occur in the future either.
        let raw = unsafe { self.into_raw_mut() };

        // SAFETY:
        // 1. `C=Dynamic`, so this is trivially true.
        // 2. This is guaranteed by the invariants of this type.
        // 3. `C=Dynamic`, so this is trivially true.
        // 4. This is guaranteed by the invariants of this type.
        // 5. This is guaranteed by the invariants of this type.
        // 6. This is guaranteed by the invariants of this type.
        // 7. This is guaranteed by the invariants of this type.
        unsafe {
            // @add-unsafe-context: Dynamic
            ReportMut::<Dynamic, T>::from_raw(raw)
        }
    }

    /// Returns a [`ReportRef`] that borrows from this reference.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn as_ref(&self) -> ReportRef<'_, C, Uncloneable, T> {
        let raw = self.as_raw_ref();

        // SAFETY:
        // 1. This is guaranteed by the invariants of this type.
        // 2. `O=Uncloneable`, so this is trivially true.
        // 3. This is guaranteed by the invariants of this type.
        // 4. This is guaranteed by the invariants of this type.
        // 5. `O=Uncloneable`, so this is trivially true.
        // 6. This is guaranteed by the invariants of this type.
        // 7. This is guaranteed by the invariants of this type.
        unsafe { ReportRef::<C, Uncloneable, T>::from_raw(raw) }
    }

    /// Like [`ReportMut::as_ref`], but consumes the [`ReportMut`] and returns a
    /// reference with the lifetime `'a`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn into_ref(self) -> ReportRef<'a, C, Uncloneable, T> {
        // SAFETY:
        // 1. We are creating an immutable reference just after this, so no mutation
        //    will occur through this `RawReportMut`.
        let raw = unsafe { self.into_raw_mut() };

        let raw = raw.into_ref();

        // SAFETY:
        // 1. This is guaranteed by the invariants of this type.
        // 2. `O=Uncloneable`, so this is trivially true.
        // 3. This is guaranteed by the invariants of this type.
        // 4. This is guaranteed by the invariants of this type.
        // 5. `O=Uncloneable`, so this is trivially true.
        // 6. This is guaranteed by the invariants of this type.
        // 7. This is guaranteed by the invariants of this type.
        unsafe { ReportRef::<C, Uncloneable, T>::from_raw(raw) }
    }

    /// Returns a new [`ReportMut`] that borrows from this one.
    ///
    /// Use this to pass a [`ReportMut`] to a function without giving up
    /// ownership of it.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{ReportMut, prelude::*};
    ///
    /// fn add_host(mut report: ReportMut<'_>) {
    ///     report.attachments_mut().push("host: db.example.com".into());
    /// }
    ///
    /// fn add_details(mut report: ReportMut<'_>) {
    ///     add_host(report.as_mut());
    ///     report.attachments_mut().push("port: 5432".into());
    /// }
    ///
    /// let mut report: Report = report!("Connection refused");
    /// add_details(report.as_mut());
    /// assert!(report.to_string().contains("port: 5432"));
    /// ```
    #[must_use]
    pub fn as_mut(&mut self) -> ReportMut<'_, C, T> {
        // SAFETY:
        // 1. If `T=Local`, then this is trivially true. If `T=SendSync`, then we are
        //    not allowed to mutate the returned raw report in a way that adds
        //    non-`Send+Sync` objects. We do not mutate the report here and the
        //    invariants of the created `ReportMut` guarantee that no such mutation can
        //    occur in the future either.
        let raw = unsafe { self.as_raw_mut() };

        // SAFETY:
        // 1. This is guaranteed by the invariants of this type.
        // 2. This is guaranteed by the invariants of this type.
        // 3. If `C` is a `Sized` type: This is guaranteed by the invariants of this
        //    type.
        // 4. This is guaranteed by the invariants of this type.
        // 5. This is guaranteed by the invariants of this type.
        // 6. If `T = SendSync`: This is guaranteed by the invariants of this type.
        // 7. If `T = Local`: This is guaranteed by the invariants of this type.
        unsafe { ReportMut::from_raw(raw) }
    }

    /// Iterates over this report and all of its descendants.
    ///
    /// See [`ReportIter`] for the order. The returned references are
    /// [`Uncloneable`]. Use [`ReportMut::iter_sub_reports`] if you need
    /// [`Cloneable`] references. See
    /// [`Report::iter_reports`](crate::Report::iter_reports) for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn iter_reports(&self) -> ReportIter<'_, Uncloneable, T> {
        self.as_ref().iter_reports()
    }

    /// Iterates over all descendants of this report.
    ///
    /// See [`ReportIter`] for the order. The returned references are always
    /// [`Cloneable`]. See
    /// [`Report::iter_sub_reports`](crate::Report::iter_sub_reports) for an
    /// example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn iter_sub_reports(&self) -> ReportIter<'_, Cloneable, T> {
        self.as_ref().iter_sub_reports()
    }

    /// Returns the [`TypeId`] of the context.
    ///
    /// See
    /// [`Report::current_context_type_id`](crate::Report::current_context_type_id)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn current_context_type_id(&self) -> TypeId {
        self.as_raw_ref().context_type_id()
    }

    /// Returns the name of the type of the context, as returned by
    /// [`core::any::type_name`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn current_context_type_name(&self) -> &'static str {
        self.as_raw_ref().context_type_name()
    }

    /// Returns the [`TypeId`] of the [handler](crate::handlers) that formats
    /// the context.
    ///
    /// See
    /// [`Report::current_context_handler_type_id`](crate::Report::current_context_handler_type_id)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn current_context_handler_type_id(&self) -> TypeId {
        self.as_raw_ref().context_handler_type_id()
    }

    /// Returns the context as a [`&dyn Any`](Any).
    ///
    /// See
    /// [`Report::current_context_as_any`](crate::Report::current_context_as_any)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn current_context_as_any(&self) -> &(dyn Any + 'static) {
        self.as_raw_ref().context_as_any()
    }

    /// Like [`ReportMut::current_context_as_any`], but returns a mutable
    /// reference.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn current_context_as_any_mut(&mut self) -> &mut (dyn Any + 'static) {
        self.as_mut().into_current_context_as_any_mut()
    }

    /// Like [`ReportMut::current_context_as_any_mut`], but consumes the
    /// [`ReportMut`] and returns a reference with the lifetime `'a`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn into_current_context_as_any_mut(self) -> &'a mut (dyn Any + 'static) {
        // SAFETY:
        // 1. We are not adding any objects
        let raw = unsafe { self.into_raw_mut() };
        raw.into_context_as_any_mut()
    }

    /// Returns the [`source`](core::error::Error::source) of the context.
    ///
    /// See
    /// [`Report::current_context_error_source`](crate::Report::current_context_error_source)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn current_context_error_source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        self.as_raw_ref().context_source()
    }

    /// Formats only the context, without attachments and children.
    ///
    /// See
    /// [`Report::format_current_context`](crate::Report::format_current_context)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn format_current_context(&self) -> impl core::fmt::Display + core::fmt::Debug {
        let report = self.as_ref().into_dynamic().into_uncloneable().into_local();
        format_helper(
            report,
            |report, formatter| crate::hooks::context_formatter::display_context(report, formatter),
            |report, formatter| crate::hooks::context_formatter::debug_context(report, formatter),
        )
    }

    /// Like [`ReportMut::format_current_context`], but ignores the installed
    /// [context formatters](crate::hooks::context_formatter) and always uses
    /// the [handler](crate::handlers) of the context.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn format_current_context_unhooked(&self) -> impl core::fmt::Display + core::fmt::Debug {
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
    pub fn format_with<H>(&self, hook: &H) -> impl core::fmt::Display + core::fmt::Debug
    where
        H: crate::hooks::report_formatter::ReportFormatter,
    {
        self.as_ref().format_with(hook)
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
        &self,
        report_formatting_function: FormattingFunction,
    ) -> ContextFormattingStyle {
        let report = self.as_ref().into_dynamic().into_uncloneable().into_local();
        crate::hooks::context_formatter::get_preferred_context_formatting_style(
            report,
            report_formatting_function,
        )
    }

    /// Like [`ReportMut::preferred_context_formatting_style`], but ignores the
    /// installed [context formatters](crate::hooks::context_formatter) and
    /// always uses the [handler](crate::handlers) of the context.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn preferred_context_formatting_style_unhooked(
        &self,
        report_formatting_function: FormattingFunction,
    ) -> ContextFormattingStyle {
        self.as_raw_ref()
            .preferred_context_formatting_style(report_formatting_function)
    }

    /// Returns the number of owned [`Report`](crate::Report)s that share this
    /// allocation.
    ///
    /// This is always 1.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn strong_count(&self) -> usize {
        self.as_raw_ref().strong_count()
    }
}

impl<'a, T> ReportMut<'a, Dynamic, T> {
    /// Returns a reference to the context if it is of type `C`.
    ///
    /// See
    /// [`Report::downcast_current_context`](crate::Report::downcast_current_context)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn downcast_current_context<C>(&self) -> Option<&C>
    where
        C: Sized + 'static,
    {
        self.as_ref().downcast_current_context()
    }

    /// Returns a mutable reference to the context if it is of type `C`.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// #[derive(Debug)]
    /// struct Unavailable {
    ///     attempts: u32,
    /// }
    /// # impl std::fmt::Display for Unavailable {
    /// #     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    /// #         write!(f, "unavailable after {} attempts", self.attempts)
    /// #     }
    /// # }
    ///
    /// let mut report: Report = report!(Unavailable { attempts: 1 }).into_dynamic();
    /// if let Some(error) = report.as_mut().downcast_current_context_mut::<Unavailable>() {
    ///     error.attempts += 1;
    /// }
    /// assert_eq!(report.downcast_current_context::<Unavailable>().unwrap().attempts, 2);
    /// ```
    #[must_use]
    pub fn downcast_current_context_mut<C>(&mut self) -> Option<&mut C>
    where
        C: Sized + 'static,
    {
        let report = self.as_mut().downcast_report().ok()?;
        Some(report.into_current_context_mut())
    }

    /// Like [`ReportMut::downcast_current_context`], but does not check the
    /// type.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The current context is of type `C`. You can check this with
    ///    [`ReportMut::current_context_type_id`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub unsafe fn downcast_current_context_unchecked<C>(&self) -> &C
    where
        C: Sized + 'static,
    {
        let report = self.as_ref();

        // SAFETY:
        // 1. Guaranteed by the caller
        unsafe { report.downcast_current_context_unchecked() }
    }

    /// Like [`ReportMut::downcast_current_context_mut`], but does not check the
    /// type.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The current context is of type `C`. You can check this with
    ///    [`ReportMut::current_context_type_id`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub unsafe fn downcast_current_context_mut_unchecked<C>(&mut self) -> &mut C
    where
        C: Sized + 'static,
    {
        let report = self.as_mut();

        // SAFETY:
        // 1. Guaranteed by the caller
        let report = unsafe { report.downcast_report_unchecked() };

        report.into_current_context_mut()
    }

    /// Converts the context type from [`Dynamic`] to `C`, if the context is of
    /// that type.
    ///
    /// Otherwise, the reference is returned unchanged as an `Err`. See
    /// [`Report::downcast_report`](crate::Report::downcast_report) for an
    /// example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn downcast_report<C>(self) -> Result<ReportMut<'a, C, T>, ReportMut<'a, Dynamic, T>>
    where
        C: Sized + 'static,
    {
        if TypeId::of::<C>() == self.current_context_type_id() {
            // SAFETY:
            // 1. We just verified that the type matches
            let report = unsafe { self.downcast_report_unchecked() };

            Ok(report)
        } else {
            Err(self)
        }
    }

    /// Like [`ReportMut::downcast_report`], but does not check the type.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The current context is of type `C`. You can check this with
    ///    [`ReportMut::current_context_type_id`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub unsafe fn downcast_report_unchecked<C>(self) -> ReportMut<'a, C, T>
    where
        C: Sized + 'static,
    {
        // SAFETY:
        // 1. If `T=Local`, then this is trivially true. If `T=SendSync`, then we are
        //    not allowed to mutate the returned raw report in a way that adds
        //    non-`Send+Sync` objects. We do not mutate the report here and the
        //    invariants of the created `ReportMut` guarantee that no such mutation can
        //    occur in the future either.
        let raw = unsafe { self.into_raw_mut() };

        // SAFETY:
        // 1. `C` is bounded by `Sized` in the function signature, so this is
        //    guaranteed.
        // 2. This is guaranteed by the invariants of this type.
        // 3. This is guaranteed by the caller
        // 4. This is guaranteed by the invariants of this type.
        // 5. This is guaranteed by the invariants of this type.
        // 6. This is guaranteed by the invariants of this type.
        // 7. This is guaranteed by the invariants of this type.
        unsafe { ReportMut::from_raw(raw) }
    }
}

impl<'a, C: ?Sized, T> core::fmt::Display for ReportMut<'a, C, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(&self.as_ref(), f)
    }
}

impl<'a, C: ?Sized, T> core::fmt::Debug for ReportMut<'a, C, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(&self.as_ref(), f)
    }
}

impl<'a, C: ?Sized> ReportMut<'a, C, SendSync> {
    /// Like [`Report::as_dyn_error`](crate::Report::as_dyn_error).
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn as_dyn_error(&self) -> &(dyn core::error::Error + Send + Sync + 'a) {
        ErrorNoSourceWrapper::new(self)
    }
}

impl<'a, C: ?Sized> ReportMut<'a, C, Local> {
    /// Like [`Report::as_dyn_error`](crate::Report::as_dyn_error), but the
    /// trait object is not `Send + Sync`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn as_dyn_error(&self) -> &(dyn core::error::Error + 'a) {
        ErrorNoSourceWrapper::new(self)
    }
}

impl<'a, C: ?Sized> AsRef<dyn core::error::Error + 'a> for ReportMut<'a, C, Local> {
    fn as_ref(&self) -> &(dyn core::error::Error + 'a) {
        ErrorNoSourceWrapper::new(self)
    }
}

impl<'a, C: ?Sized> AsRef<dyn core::error::Error + Send + Sync + 'a>
    for ReportMut<'a, C, SendSync>
{
    fn as_ref(&self) -> &(dyn core::error::Error + Send + Sync + 'a) {
        ErrorNoSourceWrapper::new(self)
    }
}

impl<'a, C: ?Sized, T> Unpin for ReportMut<'a, C, T> {}

impl<'a, C: Sized> From<ReportMut<'a, C, SendSync>> for ReportMut<'a, Dynamic, SendSync> {
    fn from(report: ReportMut<'a, C, SendSync>) -> Self {
        report.into_dynamic()
    }
}

impl<'a, C: Sized> From<ReportMut<'a, C, Local>> for ReportMut<'a, Dynamic, Local> {
    fn from(report: ReportMut<'a, C, Local>) -> Self {
        report.into_dynamic()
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
    fn test_report_mut_send_sync() {
        static_assertions::assert_impl_any!(ReportMut<'static, (), SendSync>: Send, Sync);
        static_assertions::assert_impl_any!(ReportMut<'static, String, SendSync>: Send, Sync);
        static_assertions::assert_impl_any!(ReportMut<'static, NonSend, SendSync>: Send, Sync);
        static_assertions::assert_impl_any!(ReportMut<'static, Dynamic, SendSync>: Send, Sync);

        static_assertions::assert_not_impl_any!(ReportMut<'static, (), Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportMut<'static, String, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportMut<'static, NonSend, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportMut<'static, Dynamic, Local>: Send, Sync);
    }

    #[test]
    fn test_report_mut_unpin() {
        static_assertions::assert_impl_all!(ReportMut<'static, (), SendSync>: Unpin);
        static_assertions::assert_impl_all!(ReportMut<'static, String, SendSync>: Unpin);
        static_assertions::assert_impl_all!(ReportMut<'static, NonSend, SendSync>: Unpin);
        static_assertions::assert_impl_all!(ReportMut<'static, Dynamic, SendSync>: Unpin);

        static_assertions::assert_impl_all!(ReportMut<'static, (), Local>: Unpin);
        static_assertions::assert_impl_all!(ReportMut<'static, String, Local>: Unpin);
        static_assertions::assert_impl_all!(ReportMut<'static, NonSend, Local>: Unpin);
        static_assertions::assert_impl_all!(ReportMut<'static, Dynamic, Local>: Unpin);
    }

    #[test]
    fn test_report_mut_copy_clone() {
        static_assertions::assert_not_impl_any!(ReportMut<'static, (), SendSync>: Copy, Clone);
        static_assertions::assert_not_impl_any!(ReportMut<'static, (), Local>: Copy, Clone);
        static_assertions::assert_not_impl_any!(ReportMut<'static, String, SendSync>: Copy, Clone);
        static_assertions::assert_not_impl_any!(ReportMut<'static, String, Local>: Copy, Clone);
        static_assertions::assert_not_impl_any!(ReportMut<'static, NonSend, SendSync>: Copy, Clone);
        static_assertions::assert_not_impl_any!(ReportMut<'static, NonSend, Local>: Copy, Clone);
        static_assertions::assert_not_impl_any!(ReportMut<'static, Dynamic, SendSync>: Copy, Clone);
        static_assertions::assert_not_impl_any!(ReportMut<'static, Dynamic, Local>: Copy, Clone);
    }
}
