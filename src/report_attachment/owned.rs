use core::any::{Any, TypeId};

use rootcause_internals::{
    RawAttachment,
    handlers::{AttachmentFormattingStyle, FormattingFunction},
};

use crate::{
    handlers::{self, AttachmentHandler},
    markers::{self, Dynamic, Local, SendSync},
    report_attachment::{ReportAttachmentMut, ReportAttachmentRef},
};

/// FIXME: Once rust-lang/rust#132922 gets resolved, we can make the `raw` field
/// an unsafe field and remove this module.
mod limit_field_access {
    use core::marker::PhantomData;

    use rootcause_internals::{RawAttachment, RawAttachmentMut, RawAttachmentRef};

    use crate::markers::{Dynamic, SendSync};

    /// An attachment that is not yet a part of a report.
    ///
    /// It is created with [`ReportAttachment::new`], with
    /// [`ReportAttachment::new_custom`], or with the
    /// [`report_attachment!`](crate::report_attachment!) macro. The macro can
    /// also format a string, and chooses the handler based on the type.
    ///
    /// See the [module documentation](mod@crate::report_attachment) for the
    /// type parameters. [`From`] is implemented for the conversions
    /// [`into_dynamic`] and [`into_local`]. It is also implemented for any
    /// value that [`ReportAttachment::new`] accepts, so you can write
    /// `report.attachments_mut().push(value.into())`.
    ///
    /// # Examples
    ///
    /// Choosing the type of an attachment at run time:
    ///
    /// ```
    /// use rootcause::{prelude::*, report_attachment::ReportAttachment};
    /// use serde_json::Value;
    ///
    /// /// Attaches the parsed value if possible, so that other code can use it
    /// fn body_attachment(body: &str) -> ReportAttachment {
    ///     match serde_json::from_str::<Value>(body) {
    ///         Ok(json) => report_attachment!(json).into_dynamic(),
    ///         Err(_) => report_attachment!("{} bytes that are not JSON", body.len()),
    ///     }
    /// }
    ///
    /// let json = body_attachment(r#"{"code": 7}"#);
    /// assert_eq!(json.downcast_inner::<Value>().unwrap()["code"], 7);
    ///
    /// let html = body_attachment("<html></html>");
    /// assert_eq!(html.format_inner().to_string(), "13 bytes that are not JSON");
    /// ```
    ///
    /// [`into_dynamic`]: ReportAttachment::into_dynamic
    /// [`into_local`]: ReportAttachment::into_local
    #[repr(transparent)]
    pub struct ReportAttachment<
        Attachment: ?Sized + 'static = Dynamic,
        ThreadSafety: 'static = SendSync,
    > {
        /// # Safety
        ///
        /// The following safety invariants are guaranteed to be upheld as long
        /// as this struct exists:
        ///
        /// 1. `A` must either be a type bounded by `Sized`, or `Dynamic`.
        /// 2. `T` must either be `SendSync` or `Local`.
        /// 3. If `A` is a `Sized` type: The attachment embedded in the
        ///    [`RawAttachment`] must be of type `A`.
        /// 4. If `T = SendSync`: The attachment embedded in the
        ///    [`RawAttachment`] must be `Send + Sync`.
        raw: RawAttachment,
        _attachment: PhantomData<fn(Attachment) -> Attachment>,
        _thread_safety: PhantomData<ThreadSafety>,
    }

    impl<A: ?Sized, T> ReportAttachment<A, T> {
        /// Creates a new Attachment from a raw attachment
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. `A` must either be a type bounded by `Sized`, or `Dynamic`.
        /// 2. `T` must either be `SendSync` or `Local`.
        /// 3. If `A` is a `Sized` type: The attachment embedded in the
        ///    [`RawAttachment`] must be of type `A`.
        /// 4. If `T = SendSync`: The attachment embedded in the
        ///    [`RawAttachment`] must be `Send + Sync`.
        #[must_use]
        pub(crate) unsafe fn from_raw(raw: RawAttachment) -> Self {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Guaranteed by caller
            // 2. Guaranteed by caller
            // 3. Guaranteed by caller
            // 4. Guaranteed by caller
            ReportAttachment {
                raw,
                _attachment: PhantomData,
                _thread_safety: PhantomData,
            }
        }

        /// Consumes the [`ReportAttachment`] and returns the inner
        /// [`RawAttachment`].
        #[must_use]
        pub(crate) fn into_raw(self) -> RawAttachment {
            // SAFETY: We are destroying `self`, so we no longer
            // need to uphold any safety invariants.
            self.raw
        }

        /// Creates a lifetime-bound [`RawAttachmentRef`] from the inner
        /// [`RawAttachment`].
        ///
        /// This returns a raw, read-only reference to the same attachment, but
        /// with a lifetime tied to the lifetime of `self`.
        ///
        /// # Guarantees
        ///
        /// The returned `RawAttachmentRef` refers to the same attachment data
        /// as this `ReportAttachment`, preserving the attachment's
        /// type.
        #[must_use]
        pub(crate) fn as_raw_ref(&self) -> RawAttachmentRef<'_> {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Upheld as the type parameters do not change.
            // 2. Upheld as the type parameters do not change.
            // 3. No mutation is possible through the `RawAttachmentRef`
            // 4. No mutation is possible through the `RawAttachmentRef`
            let raw = &self.raw;

            raw.as_ref()
        }

        /// Creates a lifetime-bound [`RawAttachmentMut`] from the inner
        /// [`RawAttachment`]
        ///
        /// This returns a raw, mutable reference to the same attachment, but
        /// with a lifetime tied to the lifetime of `self`.
        ///
        /// # Guarantees
        ///
        /// The returned `RawAttachmentMut` refers to the same attachment data
        /// as this `ReportAttachment`, preserving the attachment's
        /// type.
        #[must_use]
        pub(crate) fn as_raw_mut(&mut self) -> RawAttachmentMut<'_> {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Upheld as the type parameters do not change.
            // 2. Upheld as the type parameters do not change.
            // 3. While mutation is possible through the `RawAttachmentMut`, it's not
            //    possible to change the type of the attachment.
            // 4. While mutation is possible through the `RawAttachmentMut`, it's not
            //    possible to change the type of the attachment.
            let raw = &mut self.raw;

            raw.as_mut()
        }
    }
}
pub use limit_field_access::ReportAttachment;

impl<A: Sized, T> ReportAttachment<A, T> {
    /// Creates an attachment that is formatted with [`handlers::Display`].
    ///
    /// If the compiler cannot infer the thread safety, use
    /// [`ReportAttachment::new_sendsync`] or [`ReportAttachment::new_local`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn new(attachment: A) -> Self
    where
        A: markers::ObjectMarkerFor<T> + core::fmt::Display + core::fmt::Debug,
    {
        Self::new_custom::<handlers::Display>(attachment)
    }

    /// Like [`ReportAttachment::new`], but uses the handler `H` to format the
    /// value.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn new_custom<H>(attachment: A) -> Self
    where
        A: markers::ObjectMarkerFor<T>,
        H: AttachmentHandler<A>,
    {
        let raw = RawAttachment::new::<A, H>(attachment);

        // SAFETY:
        // 1. `A` is bounded by `Sized` in this impl, so this is trivially true.
        // 2. `A` is bounded by `markers::ObjectMarkerFor<T>` and this can only be
        //    implemented for `T=Local` and `T=SendSync`, so this is
        //   upheld.
        // 3. We just created the `RawAttachment` and it does indeed have an attachment
        //    of type `A`.
        // 4. If `T=Local`, then this is trivially true. If `T=SendSync`, then the bound
        //    `A: ObjectMarkerFor<SendSync>` guarantees that the attachment is
        //    `Send+Sync`.
        unsafe {
            // @add-unsafe-context: markers::ObjectMarkerFor
            ReportAttachment::from_raw(raw)
        }
    }

    /// Returns a reference to the value.
    ///
    /// For a [`Dynamic`] attachment, use [`ReportAttachment::downcast_inner`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn inner(&self) -> &A {
        self.as_ref().inner()
    }

    /// Returns a mutable reference to the value.
    ///
    /// For a [`Dynamic`] attachment, use
    /// [`ReportAttachment::downcast_inner_mut`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn inner_mut(&mut self) -> &mut A {
        self.as_mut().into_inner_mut()
    }
}

impl<A: ?Sized, T> ReportAttachment<A, T> {
    /// Converts the type of the value to [`Dynamic`].
    ///
    /// This is the same as `.into()`. It is needed for
    /// [`ReportAttachments::push`], and to put attachments of different types
    /// in one list. Use [`ReportAttachment::downcast_attachment`] to convert it
    /// back.
    ///
    /// [`ReportAttachments::push`]: crate::report_attachments::ReportAttachments::push
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{prelude::*, report_attachment::ReportAttachment};
    ///
    /// let attempts: ReportAttachment<u32> = ReportAttachment::new(3);
    /// let mut report: Report = report!("Login failed");
    /// report.attachments_mut().push(attempts.into_dynamic());
    ///
    /// let last = report.attachments_mut().pop().unwrap();
    /// let attempts: ReportAttachment<u32> = last.downcast_attachment().ok().unwrap();
    /// assert_eq!(attempts.inner(), &3);
    /// ```
    #[must_use]
    pub fn into_dynamic(self) -> ReportAttachment<Dynamic, T> {
        let raw = self.into_raw();

        // SAFETY:
        // 1. `A=Dynamic`, so this is trivially true.
        // 2. Guaranteed by the invariants of this type.
        // 3. `A=Dynamic`, so this is trivially true.
        // 4. Guaranteed by the invariants of this type.
        unsafe {
            // @add-unsafe-context: Dynamic
            ReportAttachment::<Dynamic, T>::from_raw(raw)
        }
    }

    /// Converts the thread safety to [`Local`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn into_local(self) -> ReportAttachment<A, Local> {
        let raw = self.into_raw();

        // SAFETY:
        // 1. Guaranteed by the invariants of this type.
        // 2. `T=Local`, so this is trivially true.
        // 3. Guaranteed by the invariants of this type.
        // 4. `T=Local`, so this is trivially true.
        unsafe { ReportAttachment::from_raw(raw) }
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
        self.as_ref().inner_as_any()
    }

    /// Returns the value as a [`&mut dyn Any`](Any).
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn inner_as_any_mut(&mut self) -> &mut (dyn Any + 'static) {
        self.as_mut().into_inner_as_any_mut()
    }

    /// Formats the attachment.
    ///
    /// This uses the installed [attachment
    /// formatters](crate::hooks::attachment_formatter).
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{prelude::*, report_attachment::ReportAttachment};
    ///
    /// let attachment: ReportAttachment<&str> = ReportAttachment::new("line 7");
    /// assert_eq!(attachment.format_inner().to_string(), "line 7");
    /// assert_eq!(format!("{:?}", attachment.format_inner()), "\"line 7\"");
    /// ```
    #[must_use]
    pub fn format_inner(&self) -> impl core::fmt::Display + core::fmt::Debug {
        self.as_ref().format_inner()
    }

    /// Like [`ReportAttachment::format_inner`], but only uses the handler, and
    /// not the installed hooks.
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

    /// Like [`ReportAttachment::preferred_formatting_style`], but only uses the
    /// handler, and not the installed hooks.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn preferred_formatting_style_unhooked(
        &self,
        report_formatting_function: FormattingFunction,
    ) -> AttachmentFormattingStyle {
        self.as_raw_ref()
            .preferred_formatting_style(report_formatting_function)
    }

    /// Returns a [`ReportAttachmentRef`] to the attachment.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn as_ref(&self) -> ReportAttachmentRef<'_, A> {
        let raw = self.as_raw_ref();

        // SAFETY: The safety requirements for `ReportAttachmentRef::from_raw` are
        // upheld:
        // 1. The type parameter `A` is either `Sized` or `Dynamic` (enforced by this
        //    type's documented invariants)
        // 2. If `A` is `Sized`, the attachment in `raw` is of type `A` because
        //    `as_raw_ref()` returns a reference to the same underlying attachment data
        //    that this `ReportAttachment<A>` wraps, which satisfies this type's
        //    invariant
        unsafe { ReportAttachmentRef::from_raw(raw) }
    }

    /// Returns a [`ReportAttachmentMut`] to the attachment.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn as_mut(&mut self) -> ReportAttachmentMut<'_, A> {
        let raw = self.as_raw_mut();

        // SAFETY: The safety requirements for `ReportAttachmentMut::from_raw` are
        // upheld:
        // 1. The type parameter `A` is either `Sized` or `Dynamic` (enforced by this
        //    type's documented invariants)
        // 2. If `A` is `Sized`, the attachment in `raw` is of type `A` because
        //    `as_raw_mut()` returns a mutable reference to the same underlying
        //    attachment data that this `ReportAttachment<A>` wraps, which satisfies
        //    this type's invariant
        unsafe { ReportAttachmentMut::from_raw(raw) }
    }
}

impl<A: Sized + Send + Sync> ReportAttachment<A, SendSync> {
    /// Like [`ReportAttachment::new`], but the thread safety is always
    /// [`SendSync`].
    ///
    /// Use this if the compiler cannot infer the thread safety.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn new_sendsync(attachment: A) -> Self
    where
        A: core::fmt::Display + core::fmt::Debug,
    {
        Self::new(attachment)
    }

    /// Like [`ReportAttachment::new_custom`], but the thread safety is always
    /// [`SendSync`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn new_sendsync_custom<H>(attachment: A) -> Self
    where
        H: AttachmentHandler<A>,
    {
        Self::new_custom::<H>(attachment)
    }
}

impl<A: Sized> ReportAttachment<A, Local> {
    /// Like [`ReportAttachment::new`], but the thread safety is always
    /// [`Local`].
    ///
    /// The value does not have to be `Send + Sync`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn new_local(attachment: A) -> Self
    where
        A: core::fmt::Display + core::fmt::Debug,
    {
        Self::new_custom::<handlers::Display>(attachment)
    }

    /// Like [`ReportAttachment::new_custom`], but the thread safety is always
    /// [`Local`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn new_local_custom<H>(attachment: A) -> Self
    where
        H: AttachmentHandler<A>,
    {
        Self::new_custom::<H>(attachment)
    }
}

impl<T> ReportAttachment<Dynamic, T> {
    /// Returns a reference to the value if it is of type `A`.
    ///
    /// See the [module documentation](mod@crate::report_attachment) for an
    /// example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn downcast_inner<A>(&self) -> Option<&A>
    where
        A: Sized + 'static,
    {
        self.as_ref().downcast_inner()
    }

    /// Like [`ReportAttachment::downcast_inner`], but does not check the type.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The attachment is of type `A`. You can check this with
    ///    [`ReportAttachment::inner_type_id`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub unsafe fn downcast_inner_unchecked<A>(&self) -> &A
    where
        A: Sized + 'static,
    {
        let raw = self.as_raw_ref();

        // SAFETY:
        // 1. Guaranteed by the caller
        unsafe { raw.attachment_downcast_unchecked() }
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
        let mut_ = self.as_mut().downcast_attachment().ok()?;
        Some(mut_.into_inner_mut())
    }

    /// Like [`ReportAttachment::downcast_inner_mut`], but does not check the
    /// type.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The attachment is of type `A`. You can check this with
    ///    [`ReportAttachment::inner_type_id`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub unsafe fn downcast_inner_mut_unchecked<A>(&mut self) -> &mut A
    where
        A: Sized + 'static,
    {
        let raw = self.as_raw_mut();

        // SAFETY:
        // 1. Guaranteed by the caller
        unsafe { raw.into_attachment_downcast_unchecked() }
    }

    /// Converts the attachment to a `ReportAttachment<A>` if the value is of
    /// type `A`.
    ///
    /// Otherwise, the attachment is returned unchanged as an `Err`. See
    /// [`ReportAttachment::into_dynamic`] for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn downcast_attachment<A>(self) -> Result<ReportAttachment<A, T>, Self>
    where
        A: Sized + 'static,
    {
        if TypeId::of::<A>() == self.inner_type_id() {
            // SAFETY:
            // 1. We just checked that the type IDs match
            let attachment = unsafe { self.downcast_attachment_unchecked() };

            Ok(attachment)
        } else {
            Err(self)
        }
    }

    /// Like [`ReportAttachment::downcast_attachment`], but does not check the
    /// type.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The attachment is of type `A`. You can check this with
    ///    [`ReportAttachment::inner_type_id`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub unsafe fn downcast_attachment_unchecked<A>(self) -> ReportAttachment<A, T>
    where
        A: Sized + 'static,
    {
        let raw = self.into_raw();

        // SAFETY:
        // 1. `A` is bounded by `Sized`, so this is trivially true.
        // 2. Guaranteed by the invariants of this type.
        // 3. Guaranteed by the caller
        // 4. Guaranteed by the invariants of this type.
        unsafe { ReportAttachment::<A, T>::from_raw(raw) }
    }
}

impl<A: Sized, T> From<A> for ReportAttachment<A, T>
where
    A: markers::ObjectMarkerFor<T> + core::fmt::Display + core::fmt::Debug,
{
    fn from(attachment: A) -> Self {
        ReportAttachment::new_custom::<handlers::Display>(attachment)
    }
}

impl<A: Sized, T> From<A> for ReportAttachment<Dynamic, T>
where
    A: markers::ObjectMarkerFor<T> + core::fmt::Display + core::fmt::Debug,
{
    fn from(attachment: A) -> Self {
        ReportAttachment::new_custom::<handlers::Display>(attachment).into_dynamic()
    }
}

// SAFETY: The `SendSync` marker indicates that the inner attachment
// is `Send`+`Sync`. Therefore it is safe to implement `Send`+`Sync` for the
// attachment itself.
unsafe impl<A: ?Sized> Send for ReportAttachment<A, SendSync> {}

// SAFETY: The `SendSync` marker indicates that the inner attachment
// is `Send`+`Sync`. Therefore it is safe to implement `Send`+`Sync` for the
// attachment itself.
unsafe impl<A: ?Sized> Sync for ReportAttachment<A, SendSync> {}

impl<A: ?Sized, T> Unpin for ReportAttachment<A, T> {}

macro_rules! from_impls {
    ($(
        <
            $($param:ident),*
        >:
        $attachment1:ty => $attachment2:ty,
        $thread_safety1:ty => $thread_safety2:ty,
        [$($op:ident),*]
    ),* $(,)?) => {
        $(
            impl<$($param),*> From<ReportAttachment<$attachment1, $thread_safety1>> for ReportAttachment<$attachment2, $thread_safety2>
            {
                fn from(attachment: ReportAttachment<$attachment1, $thread_safety1>) -> Self {
                    attachment
                        $(
                            .$op()
                        )*
                }
            }
        )*
    };
}

from_impls!(
    <A>: A => A, SendSync => Local, [into_local],
    <A>: A => Dynamic, SendSync => SendSync, [into_dynamic],
    <A>: A => Dynamic, SendSync => Local, [into_dynamic, into_local],
    <A>: A => Dynamic, Local => Local, [into_dynamic],
    <>:  Dynamic => Dynamic, SendSync => Local, [into_local],
);

#[cfg(test)]
mod tests {
    use alloc::string::String;

    use super::*;

    #[allow(dead_code)]
    struct NonSend(*const ());
    static_assertions::assert_not_impl_any!(NonSend: Send, Sync);

    #[test]
    fn test_attachment_send_sync() {
        static_assertions::assert_impl_all!(ReportAttachment<(), SendSync>: Send, Sync);
        static_assertions::assert_impl_all!(ReportAttachment<String, SendSync>: Send, Sync);
        static_assertions::assert_impl_all!(ReportAttachment<NonSend, SendSync>: Send, Sync);
        static_assertions::assert_impl_all!(ReportAttachment<Dynamic, SendSync>: Send, Sync);

        static_assertions::assert_not_impl_any!(ReportAttachment<(), Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportAttachment<String, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportAttachment<NonSend, Local>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportAttachment<Dynamic, Local>: Send, Sync);
    }

    #[test]
    fn test_attachment_unpin() {
        static_assertions::assert_impl_all!(ReportAttachment<(), SendSync>: Unpin);
        static_assertions::assert_impl_all!(ReportAttachment<String, SendSync>: Unpin);
        static_assertions::assert_impl_all!(ReportAttachment<NonSend, SendSync>: Unpin);
        static_assertions::assert_impl_all!(ReportAttachment<Dynamic, SendSync>: Unpin);

        static_assertions::assert_impl_all!(ReportAttachment<(), Local>: Unpin);
        static_assertions::assert_impl_all!(ReportAttachment<String, Local>: Unpin);
        static_assertions::assert_impl_all!(ReportAttachment<NonSend, Local>: Unpin);
        static_assertions::assert_impl_all!(ReportAttachment<Dynamic, Local>: Unpin);
    }

    #[test]
    fn test_attachment_copy_clone() {
        static_assertions::assert_not_impl_any!(ReportAttachment<(), SendSync>: Copy, Clone);
        static_assertions::assert_not_impl_any!(ReportAttachment<String, SendSync>: Copy, Clone);
        static_assertions::assert_not_impl_any!(ReportAttachment<NonSend, SendSync>: Copy, Clone);
        static_assertions::assert_not_impl_any!(ReportAttachment<Dynamic, SendSync>: Copy, Clone);

        static_assertions::assert_not_impl_any!(ReportAttachment<(), Local>: Copy, Clone);
        static_assertions::assert_not_impl_any!(ReportAttachment<String, Local>: Copy, Clone);
        static_assertions::assert_not_impl_any!(ReportAttachment<NonSend, Local>: Copy, Clone);
        static_assertions::assert_not_impl_any!(ReportAttachment<Dynamic, Local>: Copy, Clone);
    }
}
