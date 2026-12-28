use core::any::{Any, TypeId};

use rootcause_internals::handlers::{AttachmentFormattingStyle, FormattingFunction};

use crate::{hooks::attachment_formatter::AttachmentParent, markers::Dynamic, util::format_helper};

/// FIXME: Once rust-lang/rust#132922 gets resolved, we can make the `raw` field
/// an unsafe field and remove this module.
mod limit_field_access {
    use core::marker::PhantomData;

    use rootcause_internals::RawAttachmentRef;

    use crate::markers::Dynamic;

    /// A reference to a [`ReportAttachment`].
    ///
    /// You normally get it from [`Report::attachments`]. It implements `Copy`,
    /// and its methods return references with the full lifetime `'a`.
    ///
    /// The [`Display`](core::fmt::Display) and [`Debug`](core::fmt::Debug)
    /// implementations do the same as [`format_inner`](Self::format_inner).
    ///
    /// # Examples
    ///
    /// Collecting the text of the attachments of the root, for example to show
    /// them in a user interface:
    ///
    /// ```
    /// use rootcause::{hooks::builtin_hooks::location::Location, prelude::*};
    ///
    /// fn details(report: &Report) -> Vec<String> {
    ///     report
    ///         .attachments()
    ///         .iter()
    ///         // Users do not need the source location
    ///         .filter(|attachment| attachment.downcast_inner::<Location>().is_none())
    ///         .map(|attachment| attachment.to_string())
    ///         .collect()
    /// }
    ///
    /// let report: Report = report!("Invalid form").attach("field: age").attach("value: -3");
    /// assert_eq!(details(&report), ["field: age", "value: -3"]);
    /// ```
    ///
    /// [`ReportAttachment`]: crate::report_attachment::ReportAttachment
    /// [`Report::attachments`]: crate::Report::attachments
    #[repr(transparent)]
    pub struct ReportAttachmentRef<'a, Attachment: ?Sized + 'static = Dynamic> {
        /// # Safety
        ///
        /// The following safety invariants are guaranteed to be upheld as long
        /// as this struct exists:
        ///
        /// 1. `A` must either be a type bounded by `Sized`, or `Dynamic`.
        /// 2. If `A` is a `Sized` type: The attachment embedded in the
        ///    [`RawAttachmentRef`] must be of type `A`.
        raw: RawAttachmentRef<'a>,
        _attachment: PhantomData<fn(Attachment) -> Attachment>,
    }

    impl<'a, A: ?Sized> ReportAttachmentRef<'a, A> {
        /// Creates a new AttachmentRef from a raw attachment reference
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. `A` must either be a type bounded by `Sized`, or `Dynamic`.
        /// 2. If `A` is a `Sized` type: The attachment embedded in the
        ///    [`RawAttachmentRef`] must be of type `A`.
        #[must_use]
        pub(crate) unsafe fn from_raw(raw: RawAttachmentRef<'a>) -> Self {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Guaranteed by the caller
            // 2. Guaranteed by the caller
            ReportAttachmentRef {
                raw,
                _attachment: PhantomData,
            }
        }

        /// Returns the underlying raw attachment reference
        #[must_use]
        pub(crate) fn as_raw_ref(self) -> RawAttachmentRef<'a> {
            // We are destroying `self`, so we no longer
            // need to uphold any safety invariants.
            self.raw
        }
    }

    // SAFETY: We must uphold the safety invariants of the raw field for both the
    // original and the copy:
    // 1. This remains true for both the original and the copy
    // 2. This remains true for both the original and the copy
    impl<'a, A: ?Sized> Copy for ReportAttachmentRef<'a, A> {}
}

pub use limit_field_access::ReportAttachmentRef;

impl<'a, A: ?Sized> Clone for ReportAttachmentRef<'a, A> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<'a, A: Sized> ReportAttachmentRef<'a, A> {
    /// Returns a reference to the value.
    ///
    /// For a [`Dynamic`] attachment, use
    /// [`ReportAttachmentRef::downcast_inner`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn inner(self) -> &'a A {
        let raw = self.as_raw_ref();

        // SAFETY:
        // 1. Guaranteed by the invariants of this type.
        unsafe { raw.attachment_downcast_unchecked() }
    }
}

impl<'a, A: ?Sized> ReportAttachmentRef<'a, A> {
    /// Returns the [`TypeId`] of the value, also if the attachment is
    /// [`Dynamic`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn inner_type_id(self) -> TypeId {
        self.as_raw_ref().attachment_type_id()
    }

    /// Returns the [`type_name`](core::any::type_name) of the value.
    ///
    /// This is useful for debugging, for example if a downcast does not find an
    /// attachment that you expect.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// let report: Report = report!("Invalid form").attach(String::from("age"));
    /// let types: Vec<&str> = report
    ///     .attachments()
    ///     .iter()
    ///     .map(|attachment| attachment.inner_type_name())
    ///     .collect();
    /// // The type is `String`, so `downcast_inner::<&str>()` returns `None`
    /// assert_eq!(types[1], "alloc::string::String");
    /// ```
    #[must_use]
    pub fn inner_type_name(self) -> &'static str {
        self.as_raw_ref().attachment_type_name()
    }

    /// Returns the [`TypeId`] of the [handler](crate::handlers) that was chosen
    /// when the attachment was created.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn inner_handler_type_id(self) -> TypeId {
        self.as_raw_ref().attachment_handler_type_id()
    }

    /// Returns the value as a [`&dyn Any`](Any), for example to pass it to code
    /// that does not use rootcause.
    ///
    /// Use [`ReportAttachmentRef::downcast_inner`] to get a value of a known
    /// type.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn inner_as_any(self) -> &'a (dyn Any + 'static) {
        self.as_raw_ref().attachment_as_any()
    }

    /// Formats the attachment.
    ///
    /// This uses the installed [attachment
    /// formatters](crate::hooks::attachment_formatter), and calls them without
    /// an [`AttachmentParent`]. See
    /// [`ReportAttachment::format_inner`](crate::report_attachment::ReportAttachment::format_inner)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn format_inner(self) -> impl core::fmt::Display + core::fmt::Debug {
        format_helper(
            self.into_dynamic(),
            |attachment, formatter| {
                crate::hooks::attachment_formatter::display_attachment(attachment, None, formatter)
            },
            |attachment, formatter| {
                crate::hooks::attachment_formatter::debug_attachment(attachment, None, formatter)
            },
        )
    }

    /// Like [`ReportAttachmentRef::format_inner`], but tells the hooks which
    /// report the attachment is a part of.
    ///
    /// This is meant for implementing a
    /// [`ReportFormatter`](crate::hooks::report_formatter::ReportFormatter).
    /// See [`AttachmentParent::new`] for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn format_inner_with_parent(
        self,
        parent: AttachmentParent<'_>,
    ) -> impl core::fmt::Display + core::fmt::Debug {
        format_helper(
            (self.into_dynamic(), parent),
            |(attachment, parent), formatter| {
                crate::hooks::attachment_formatter::display_attachment(
                    attachment,
                    Some(parent),
                    formatter,
                )
            },
            |(attachment, parent), formatter| {
                crate::hooks::attachment_formatter::debug_attachment(
                    attachment,
                    Some(parent),
                    formatter,
                )
            },
        )
    }

    /// Like [`ReportAttachmentRef::format_inner`], but only uses the handler,
    /// and not the installed hooks.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn format_inner_unhooked(self) -> impl core::fmt::Display + core::fmt::Debug {
        format_helper(
            self.as_raw_ref(),
            |attachment, formatter| attachment.attachment_display(formatter),
            |attachment, formatter| attachment.attachment_debug(formatter),
        )
    }

    /// Converts the type of the value to [`Dynamic`].
    ///
    /// This is the same as `.into()`. Use
    /// [`ReportAttachmentRef::downcast_attachment`] to convert the reference
    /// back.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn into_dynamic(self) -> ReportAttachmentRef<'a, Dynamic> {
        let raw = self.as_raw_ref();

        // SAFETY:
        // 1. `A=Dynamic`, so this is trivially satisfied
        // 2. `A=Dynamic`, so this is trivially satisfied
        unsafe {
            // @add-unsafe-context: Dynamic
            ReportAttachmentRef::<Dynamic>::from_raw(raw)
        }
    }

    /// Returns the preferred placement, priority and formatting function of the
    /// attachment.
    ///
    /// The argument is the function that the report is formatted with. This is
    /// meant for implementing a
    /// [`ReportFormatter`](crate::hooks::report_formatter::ReportFormatter). It
    /// uses the installed [attachment
    /// formatters](crate::hooks::attachment_formatter).
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn preferred_formatting_style(
        self,
        report_formatting_function: FormattingFunction,
    ) -> AttachmentFormattingStyle {
        crate::hooks::attachment_formatter::get_preferred_formatting_style(
            self.into_dynamic(),
            report_formatting_function,
        )
    }

    /// Like [`ReportAttachmentRef::preferred_formatting_style`], but only uses
    /// the handler, and not the installed hooks.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn preferred_formatting_style_unhooked(
        self,
        report_formatting_function: FormattingFunction,
    ) -> AttachmentFormattingStyle {
        self.as_raw_ref()
            .preferred_formatting_style(report_formatting_function)
    }
}

impl<'a> ReportAttachmentRef<'a, Dynamic> {
    /// Converts the reference to a `ReportAttachmentRef<A>` if the value is of
    /// type `A`.
    ///
    /// Use [`ReportAttachmentRef::downcast_inner`] if you only need the value.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn downcast_attachment<A>(self) -> Option<ReportAttachmentRef<'a, A>>
    where
        A: Sized + 'static,
    {
        if TypeId::of::<A>() == self.inner_type_id() {
            // SAFETY:
            // 1. We just checked that the types match
            let attachment = unsafe { self.downcast_attachment_unchecked() };

            Some(attachment)
        } else {
            None
        }
    }

    /// Like [`ReportAttachmentRef::downcast_attachment`], but does not check
    /// the type.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The attachment is of type `A`. You can check this with
    ///    [`ReportAttachmentRef::inner_type_id`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub unsafe fn downcast_attachment_unchecked<A>(self) -> ReportAttachmentRef<'a, A>
    where
        A: Sized + 'static,
    {
        let raw = self.as_raw_ref();

        // SAFETY:
        // 1. `A` is bounded by `Sized` in the function signature, so this is satisfied.
        // 2. Guaranteed by the caller
        unsafe { ReportAttachmentRef::from_raw(raw) }
    }

    /// Returns a reference to the value if it is of type `A`.
    ///
    /// See the [module documentation](mod@crate::report_attachment) for an
    /// example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn downcast_inner<A>(self) -> Option<&'a A>
    where
        A: Sized + 'static,
    {
        Some(self.downcast_attachment()?.inner())
    }

    /// Like [`ReportAttachmentRef::downcast_inner`], but does not check the
    /// type.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The attachment is of type `A`. You can check this with
    ///    [`ReportAttachmentRef::inner_type_id`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub unsafe fn downcast_inner_unchecked<A>(self) -> &'a A
    where
        A: Sized + 'static,
    {
        let raw = self.as_raw_ref();

        // SAFETY:
        // 1. Guaranteed by the caller
        unsafe { raw.attachment_downcast_unchecked() }
    }
}

impl<'a, A: ?Sized> core::fmt::Display for ReportAttachmentRef<'a, A> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let report: ReportAttachmentRef<'_, Dynamic> = self.into_dynamic();
        crate::hooks::attachment_formatter::display_attachment(report, None, formatter)
    }
}

impl<'a, A: ?Sized> core::fmt::Debug for ReportAttachmentRef<'a, A> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let report: ReportAttachmentRef<'_, Dynamic> = self.into_dynamic();
        crate::hooks::attachment_formatter::debug_attachment(report, None, formatter)
    }
}

impl<'a, A: ?Sized> Unpin for ReportAttachmentRef<'a, A> {}

impl<'a, A: Sized> From<ReportAttachmentRef<'a, A>> for ReportAttachmentRef<'a, Dynamic> {
    fn from(value: ReportAttachmentRef<'a, A>) -> Self {
        value.into_dynamic()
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
    fn test_attachment_ref_send_sync() {
        static_assertions::assert_not_impl_any!(ReportAttachmentRef<'static, ()>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportAttachmentRef<'static, String>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportAttachmentRef<'static, NonSend>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportAttachmentRef<'static, Dynamic>: Send, Sync);
    }

    #[test]
    fn test_attachment_ref_unpin() {
        static_assertions::assert_impl_all!(ReportAttachmentRef<'static, ()>: Unpin);
        static_assertions::assert_impl_all!(ReportAttachmentRef<'static, String>: Unpin);
        static_assertions::assert_impl_all!(ReportAttachmentRef<'static, NonSend>: Unpin);
        static_assertions::assert_impl_all!(ReportAttachmentRef<'static, Dynamic>: Unpin);
    }

    #[test]
    fn test_attachment_ref_copy_clone() {
        static_assertions::assert_impl_all!(ReportAttachmentRef<'static, ()>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportAttachmentRef<'static, String>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportAttachmentRef<'static, NonSend>: Copy, Clone);
        static_assertions::assert_impl_all!(ReportAttachmentRef<'static, Dynamic>: Copy, Clone);
    }
}
