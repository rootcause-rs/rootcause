use core::any::{Any, TypeId};

use rootcause_internals::handlers::{AttachmentFormattingStyle, FormattingFunction};

use crate::{markers::Dynamic, report_attachment::ReportAttachmentRef};

/// FIXME: Once rust-lang/rust#132922 gets resolved, we can make the `raw` field
/// an unsafe field and remove this module.
mod limit_field_access {
    use core::marker::PhantomData;

    use rootcause_internals::{RawAttachmentMut, RawAttachmentRef};

    use crate::markers::Dynamic;

    /// A mutable reference to a [`ReportAttachment`].
    ///
    /// You normally get it from [`ReportAttachments::iter_mut`], which has an
    /// example.
    ///
    /// The methods that start with `into_`, and [`downcast_attachment`],
    /// consume the reference and return one with the full lifetime `'a`. The
    /// methods that take `&self` or `&mut self` borrow from this reference. Use
    /// [`as_mut`] to keep the original.
    ///
    /// [`downcast_attachment`]: ReportAttachmentMut::downcast_attachment
    /// [`as_mut`]: ReportAttachmentMut::as_mut
    ///
    /// [`ReportAttachment`]: crate::report_attachment::ReportAttachment
    /// [`ReportAttachments::iter_mut`]: crate::report_attachments::ReportAttachments::iter_mut
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[repr(transparent)]
    pub struct ReportAttachmentMut<'a, Attachment: ?Sized + 'static = Dynamic> {
        /// # Safety
        ///
        /// The following safety invariants are guaranteed to be upheld as long
        /// as this struct exists:
        ///
        /// 1. `A` must either be a type bounded by `Sized`, or `Dynamic`.
        /// 2. If `A` is a `Sized` type: The attachment embedded in the
        ///    [`RawAttachmentMut`] must be of type `A`.
        raw: RawAttachmentMut<'a>,
        _attachment: PhantomData<fn(Attachment) -> Attachment>,
    }

    impl<'a, A: ?Sized + 'static> ReportAttachmentMut<'a, A> {
        /// Creates a new [`ReportAttachmentMut`] from a raw attachment mutable
        /// reference.
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. `A` must either be a type bounded by `Sized`, or `Dynamic`.
        /// 2. If `A` is a `Sized` type: The attachment embedded in the
        ///    [`RawAttachmentMut`] must be of type `A`.
        #[must_use]
        pub(crate) unsafe fn from_raw(raw: RawAttachmentMut<'a>) -> Self {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Guaranteed by the caller
            // 2. Guaranteed by the caller
            ReportAttachmentMut {
                raw,
                _attachment: PhantomData,
            }
        }

        /// Creates a raw reference to the underlying attachment, with a shorter
        /// lifetime.
        ///
        /// This returns a raw, read-only reference to the same attachment, but
        /// with a lifetime tied to the lifetime of `self`.
        ///
        /// # Guarantees
        ///
        /// The returned `RawAttachmentRef` refers to the same attachment data
        /// as this `ReportAttachmentMut`, preserving the attachment's
        /// type.
        #[must_use]
        pub(crate) fn as_raw_ref<'b>(&'b self) -> RawAttachmentRef<'b> {
            // SAFETY: We need to uphold the safety invariants of the raw field:
            // 1. Upheld as the type parameter does not change.
            // 2. Upheld as the type parameter does not change.
            let raw: &RawAttachmentMut<'_> = &self.raw;

            raw.as_ref()
        }

        /// Returns the underlying raw attachment reference.
        #[must_use]
        pub(crate) fn into_raw_mut(self) -> RawAttachmentMut<'a> {
            // We are destroying `self`, so we no longer
            // need to uphold any safety invariants.
            self.raw
        }

        /// Creates a raw reference to the underlying attachment.
        ///
        /// This returns a raw, mutable reference to the same attachment, but
        /// with a lifetime tied to the lifetime of `self`.
        ///
        /// # Guarantees
        ///
        /// The returned `RawAttachmentMut` refers to the same attachment data
        /// as this `ReportAttachmentMut`, preserving the attachment's
        /// type.
        pub(crate) fn as_raw_mut<'b>(&'b mut self) -> RawAttachmentMut<'b> {
            // SAFETY: We need to uphold the safety invariants of the raw field:
            // 1. Upheld as the type parameter does not change.
            // 2. Upheld as the type parameter does not change.
            let raw = &mut self.raw;

            raw.reborrow()
        }
    }
}

pub use limit_field_access::ReportAttachmentMut;

impl<'a, A: Sized> ReportAttachmentMut<'a, A> {
    /// Returns a reference to the value.
    ///
    /// For a [`Dynamic`] attachment, use
    /// [`ReportAttachmentMut::downcast_inner`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn inner(&self) -> &A {
        self.as_ref().inner()
    }

    /// Returns a mutable reference to the value.
    ///
    /// For a [`Dynamic`] attachment, use
    /// [`ReportAttachmentMut::downcast_inner_mut`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn inner_mut(&mut self) -> &mut A {
        self.as_mut().into_inner_mut()
    }

    /// Like [`ReportAttachmentMut::inner_mut`], but returns a reference with
    /// the full lifetime `'a`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn into_inner_mut(self) -> &'a mut A {
        let raw = self.into_raw_mut();

        // SAFETY:
        // 1. Guaranteed by the invariants of this type.
        unsafe { raw.into_attachment_downcast_unchecked() }
    }
}

impl<'a, A: ?Sized> ReportAttachmentMut<'a, A> {
    /// Converts the type of the value to [`Dynamic`].
    ///
    /// This is the same as `.into()`. Use
    /// [`ReportAttachmentMut::downcast_attachment`] to convert the reference
    /// back.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn into_dynamic(self) -> ReportAttachmentMut<'a, Dynamic> {
        let raw = self.into_raw_mut();

        // SAFETY:
        // 1. Trivially true.
        // 2. Not `Sized`.
        unsafe {
            // @add-unsafe-context: Dynamic
            ReportAttachmentMut::<Dynamic>::from_raw(raw)
        }
    }

    /// Returns a [`ReportAttachmentRef`] that borrows from this reference.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn as_ref(&self) -> ReportAttachmentRef<'_, A> {
        let raw = self.as_raw_ref();

        // SAFETY:
        // 1. Guaranteed by invariants of this type combined with the fact that
        //    `as_raw_ref` returns a reference to the same attachment.
        // 2. Guaranteed by invariants of this type combined with the fact that
        //    `as_raw_ref` returns a reference to the same attachment.
        unsafe {
            // @add-unsafe-context: RawAttachmentRef
            ReportAttachmentRef::<A>::from_raw(raw)
        }
    }

    /// Like [`ReportAttachmentMut::as_ref`], but returns a reference with the
    /// full lifetime `'a`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn into_ref(self) -> ReportAttachmentRef<'a, A> {
        let raw = self.into_raw_mut();

        let raw = raw.into_ref();

        // SAFETY:
        // 1. Guaranteed by invariants of this type.
        // 2. Guaranteed by invariants of this type.
        unsafe { ReportAttachmentRef::<A>::from_raw(raw) }
    }

    /// Returns a [`ReportAttachmentMut`] that borrows from this reference.
    ///
    /// Use this to call a method that consumes the reference, and still be able
    /// to use the original one afterwards.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn as_mut(&mut self) -> ReportAttachmentMut<'_, A> {
        let raw = self.as_raw_mut();

        // SAFETY:
        // 1. Guaranteed by invariants of this type.
        // 2. Guaranteed by invariants of this type.
        unsafe {
            // @add-unsafe-context: RawAttachmentMut
            ReportAttachmentMut::from_raw(raw)
        }
    }

    /// Returns the [`TypeId`] of the value, also if the attachment is
    /// [`Dynamic`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn inner_type_id(&self) -> TypeId {
        self.as_raw_ref().attachment_type_id()
    }

    /// Returns the [`type_name`](core::any::type_name) of the value.
    ///
    /// See [`ReportAttachmentRef::inner_type_name`] for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn inner_type_name(&self) -> &'static str {
        self.as_raw_ref().attachment_type_name()
    }

    /// Returns the [`TypeId`] of the [handler](crate::handlers) that was chosen
    /// when the attachment was created.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn inner_handler_type_id(&self) -> TypeId {
        self.as_raw_ref().attachment_handler_type_id()
    }

    /// Returns the value as a [`&dyn Any`](Any).
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn inner_as_any(&self) -> &(dyn Any + 'static) {
        self.as_raw_ref().attachment_as_any()
    }

    /// Returns the value as a [`&mut dyn Any`](Any).
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn inner_as_any_mut(&mut self) -> &mut (dyn Any + 'static) {
        self.as_mut().into_inner_as_any_mut()
    }

    /// Like [`ReportAttachmentMut::inner_as_any_mut`], but returns a reference
    /// with the full lifetime `'a`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn into_inner_as_any_mut(self) -> &'a mut (dyn Any + 'static) {
        let raw = self.into_raw_mut();
        raw.into_attachment_as_any_mut()
    }

    /// Formats the attachment.
    ///
    /// This uses the installed [attachment
    /// formatters](crate::hooks::attachment_formatter). See
    /// [`ReportAttachment::format_inner`](crate::report_attachment::ReportAttachment::format_inner)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn format_inner(&self) -> impl core::fmt::Display + core::fmt::Debug {
        self.as_ref().format_inner()
    }

    /// Like [`ReportAttachmentMut::format_inner`], but only uses the handler,
    /// and not the installed hooks.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn format_inner_unhooked(&self) -> impl core::fmt::Display + core::fmt::Debug {
        self.as_ref().format_inner_unhooked()
    }

    /// Returns the preferred placement, priority and formatting function of the
    /// attachment.
    ///
    /// See [`ReportAttachmentRef::preferred_formatting_style`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn preferred_formatting_style(
        &self,
        report_formatting_function: FormattingFunction,
    ) -> AttachmentFormattingStyle {
        self.as_ref()
            .preferred_formatting_style(report_formatting_function)
    }

    /// Like [`ReportAttachmentMut::preferred_formatting_style`], but only uses
    /// the handler, and not the installed hooks.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn preferred_formatting_style_unhooked(
        &self,
        report_formatting_function: FormattingFunction,
    ) -> AttachmentFormattingStyle {
        self.as_raw_ref()
            .preferred_formatting_style(report_formatting_function)
    }
}

impl<'a> ReportAttachmentMut<'a, Dynamic> {
    /// Converts the reference to a `ReportAttachmentMut<A>` if the value is of
    /// type `A`.
    ///
    /// Otherwise, the reference is returned unchanged as an `Err`. Use
    /// [`ReportAttachmentMut::downcast_inner_mut`] if you only need the value.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn downcast_attachment<A>(self) -> Result<ReportAttachmentMut<'a, A>, Self>
    where
        A: Sized + 'static,
    {
        if TypeId::of::<A>() == self.inner_type_id() {
            // SAFETY:
            // 1. We just checked that the types match
            let attachment = unsafe { self.downcast_attachment_unchecked() };
            Ok(attachment)
        } else {
            Err(self)
        }
    }

    /// Like [`ReportAttachmentMut::downcast_attachment`], but does not check
    /// the type.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The attachment is of type `A`. You can check this with
    ///    [`ReportAttachmentMut::inner_type_id`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub unsafe fn downcast_attachment_unchecked<A>(self) -> ReportAttachmentMut<'a, A>
    where
        A: Sized + 'static,
    {
        let raw = self.into_raw_mut();

        // SAFETY:
        // 1. `A` is bounded by `Sized` in the function signature, so this is satisfied.
        // 2. Guaranteed by the caller
        unsafe { ReportAttachmentMut::from_raw(raw) }
    }

    /// Returns a reference to the value if it is of type `A`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn downcast_inner<A>(&self) -> Option<&A>
    where
        A: Sized + 'static,
    {
        self.as_ref().downcast_inner()
    }

    /// Like [`ReportAttachmentMut::downcast_inner`], but does not check the
    /// type.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The attachment is of type `A`. You can check this with
    ///    [`ReportAttachmentMut::inner_type_id`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub unsafe fn downcast_inner_unchecked<A>(&self) -> &A
    where
        A: Sized + 'static,
    {
        let ref_ = self.as_ref();
        // SAFETY:
        // 1. Guaranteed by the caller
        unsafe { ref_.downcast_inner_unchecked() }
    }

    /// Returns a mutable reference to the value if it is of type `A`.
    ///
    /// See
    /// [`ReportAttachments::iter_mut`](crate::report_attachments::ReportAttachments::iter_mut)
    /// for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn downcast_inner_mut<A>(&mut self) -> Option<&mut A>
    where
        A: Sized + 'static,
    {
        if TypeId::of::<A>() == self.inner_type_id() {
            // SAFETY:
            // 1. We just checked that the types match
            let attachment = unsafe { self.downcast_inner_mut_unchecked() };
            Some(attachment)
        } else {
            None
        }
    }

    /// Like [`ReportAttachmentMut::downcast_inner_mut`], but does not check the
    /// type.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The attachment is of type `A`. You can check this with
    ///    [`ReportAttachmentMut::inner_type_id`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub unsafe fn downcast_inner_mut_unchecked<A>(&mut self) -> &mut A
    where
        A: Sized + 'static,
    {
        let raw = self.as_raw_mut();

        // SAFETY:
        // 1. Ensured by the caller.
        unsafe { raw.into_attachment_downcast_unchecked() }
    }
}

impl<'a, A: ?Sized> core::fmt::Display for ReportAttachmentMut<'a, A> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(&self.as_ref(), formatter)
    }
}

impl<'a, A: ?Sized> core::fmt::Debug for ReportAttachmentMut<'a, A> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(&self.as_ref(), formatter)
    }
}

impl<'a, A: ?Sized> Unpin for ReportAttachmentMut<'a, A> {}

impl<'a, A: Sized> From<ReportAttachmentMut<'a, A>> for ReportAttachmentMut<'a, Dynamic> {
    fn from(value: ReportAttachmentMut<'a, A>) -> Self {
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
    fn report_attachment_mut_is_never_send_sync() {
        static_assertions::assert_not_impl_any!(ReportAttachmentMut<'static, ()>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportAttachmentMut<'static, String>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportAttachmentMut<'static, NonSend>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportAttachmentMut<'static, Dynamic>: Send, Sync);
    }

    #[test]
    fn report_attachment_mut_is_always_unpin() {
        static_assertions::assert_impl_all!(ReportAttachmentMut<'static, ()>: Unpin);
        static_assertions::assert_impl_all!(ReportAttachmentMut<'static, String>: Unpin);
        static_assertions::assert_impl_all!(ReportAttachmentMut<'static, NonSend>: Unpin);
        static_assertions::assert_impl_all!(ReportAttachmentMut<'static, Dynamic>: Unpin);
    }

    #[test]
    fn test_report_mut_is_never_copy_clone() {
        static_assertions::assert_not_impl_any!(ReportAttachmentMut<'static, ()>: Copy, Clone);
        static_assertions::assert_not_impl_any!(ReportAttachmentMut<'static, String>: Copy, Clone);
        static_assertions::assert_not_impl_any!(ReportAttachmentMut<'static, NonSend>: Copy, Clone);
        static_assertions::assert_not_impl_any!(ReportAttachmentMut<'static, Dynamic>: Copy, Clone);
    }
}
