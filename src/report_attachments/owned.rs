use alloc::vec::Vec;

use crate::{
    markers::{Dynamic, Local, SendSync},
    report_attachment::{ReportAttachment, ReportAttachmentMut, ReportAttachmentRef},
    report_attachments::{
        ReportAttachmentsIntoIter, ReportAttachmentsIter, ReportAttachmentsIterMut,
    },
};

/// FIXME: Once rust-lang/rust#132922 gets resolved, we can make the `raw` field
/// an unsafe field and remove this module.
mod limit_field_access {
    use alloc::vec::Vec;
    use core::marker::PhantomData;

    use rootcause_internals::RawAttachment;

    use crate::markers::SendSync;

    /// A list of attachments, which can have different types.
    ///
    /// It works like a `Vec<ReportAttachment>`, but only has the most common
    /// methods. You can also create it with [`FromIterator`], or with [`From`]
    /// for a `Vec` or an array. [`From`] is also implemented for the conversion
    /// [`into_local`].
    ///
    /// The attachments are in the order in which they were added. In a new
    /// report, the source location is normally the first one. With
    /// [`Report::from_parts`], it comes after the attachments that you pass. A
    /// formatted report can show the attachments in a different order, because
    /// it sorts them by [priority](crate::handlers::AttachmentFormattingStyle).
    ///
    /// [`into_local`]: ReportAttachments::into_local
    /// [`Report::from_parts`]: crate::Report::from_parts
    ///
    /// # Examples
    ///
    /// Adding the same attachments to several reports. The list does not
    /// implement `Clone`, so this uses a function that creates it:
    ///
    /// ```
    /// use std::env::consts::{ARCH, OS};
    ///
    /// use rootcause::{prelude::*, report_attachments::ReportAttachments};
    ///
    /// fn platform() -> ReportAttachments {
    ///     ReportAttachments::from([
    ///         report_attachment!("os: {OS}"),
    ///         report_attachment!("arch: {ARCH}"),
    ///     ])
    /// }
    ///
    /// let mut missing: Report = report!("The driver is missing");
    /// missing.attachments_mut().extend(platform());
    ///
    /// let mut outdated: Report = report!("The driver is outdated").attach("version: 2");
    /// outdated.attachments_mut().extend(platform());
    /// # assert!(missing.to_string().contains(&format!("os: {OS}
    /// ")));
    /// # assert!(outdated.to_string().ends_with(&format!("arch: {ARCH}
    /// ")));
    /// ```
    #[repr(transparent)]
    pub struct ReportAttachments<ThreadSafety: 'static = SendSync> {
        /// # Safety
        ///
        /// The following safety invariants are guaranteed to be upheld as long
        /// as this struct exists:
        ///
        /// 1. Either the collection must be empty or `T` must either be
        ///    `SendSync` or `Local`.
        /// 2. If `T = SendSync`: All of the inner attachments must be `Send +
        ///    Sync`.
        raw: Vec<RawAttachment>,
        _thread_safety: PhantomData<ThreadSafety>,
    }

    impl<T> ReportAttachments<T> {
        /// Creates a new [`ReportAttachments`] from a vector of raw attachments
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. Either the collection must be empty or `T` must either be
        ///    `SendSync` or `Local`.
        /// 2. If `T = SendSync`: All of the inner attachments must be `Send +
        ///    Sync`.
        #[must_use]
        pub(crate) unsafe fn from_raw(raw: Vec<RawAttachment>) -> Self {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Guaranteed by the caller
            // 2. Guaranteed by the caller
            Self {
                raw,
                _thread_safety: PhantomData,
            }
        }

        /// Creates a reference to [`ReportAttachments`] from reference to a
        /// vector of raw attachments
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. Either the collection must be empty or `T` must either be
        ///    `SendSync` or `Local`.
        /// 2. If `T = SendSync`: All of the inner attachments must be `Send +
        ///    Sync`.
        #[must_use]
        pub(crate) unsafe fn from_raw_ref(raw: &Vec<RawAttachment>) -> &Self {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Guaranteed by the caller
            // 2. Guaranteed by the caller
            let raw_ptr = core::ptr::from_ref(raw).cast::<Self>();

            // SAFETY:
            // - The raw pointer is derived from a valid reference with the same lifetime
            //   and representation
            // - Creating this reference does not violate any aliasing rules as we are only
            //   creating a shared reference
            // - The type invariants of `Self` are upheld as per the caller's guarantee
            unsafe { &*raw_ptr }
        }

        /// Creates a mutable reference to [`ReportAttachments`] from a mutable
        /// vector of raw attachments
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. Either the collection must be empty or `T` must either be
        ///    `SendSync` or `Local`.
        /// 2. If `T = SendSync`: All of the inner attachments must be `Send +
        ///    Sync`.
        #[must_use]
        pub(crate) unsafe fn from_raw_mut(raw: &mut Vec<RawAttachment>) -> &mut Self {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Guaranteed by the caller
            // 2. Guaranteed by the caller
            let raw_ptr = core::ptr::from_mut(raw).cast::<Self>();

            // SAFETY:
            // - This raw pointer is derived from a valid reference with the same lifetime
            //   and representation
            // - Creating this reference does not violate any aliasing rules as we are only
            //   creating a mutable reference from a different mutable reference which will
            //   no longer be used.
            // - The type invariants of `Self` are upheld as per the caller's guarantee
            unsafe { &mut *raw_ptr }
        }

        /// Provides ownership of the inner raw attachments vector
        #[must_use]
        pub(crate) fn into_raw(self) -> Vec<RawAttachment> {
            // We are destroying `self`, so we no longer
            // need to uphold any safety invariants.
            self.raw
        }

        /// Provides access to the inner raw attachments vector
        #[must_use]
        pub(crate) fn as_raw(&self) -> &Vec<RawAttachment> {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Upheld as the type parameters do not change.
            // 2. This remains true for the duration of the reference
            &self.raw
        }

        /// Provides mutable access to the inner raw attachments vector
        ///
        /// # Safety
        ///
        /// The caller must ensure:
        ///
        /// 1. If the collection is mutated so that is becomes non-empty, then
        ///    `T` must be either be `SendSync` or `Local`.
        /// 2. If `T = SendSync`: No mutation is performed that invalidates the
        ///    invariant that all inner attachments are `Send + Sync`.
        #[must_use]
        pub(crate) unsafe fn as_raw_mut(&mut self) -> &mut Vec<RawAttachment> {
            // SAFETY: We must uphold the safety invariants of the raw field:
            // 1. Upheld as the type parameters do not change.
            // 2. Guaranteed by the caller
            &mut self.raw
        }
    }
}
pub use limit_field_access::ReportAttachments;

impl<T> ReportAttachments<T> {
    /// Creates an empty list, without allocating.
    ///
    /// If the compiler cannot infer the thread safety, use
    /// [`ReportAttachments::new_sendsync`] or [`ReportAttachments::new_local`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn new() -> Self {
        // SAFETY:
        // 1. The collection is empty, so the first invariant is upheld.
        // 2. An empty Vec trivially upholds all safety invariants.
        unsafe { Self::from_raw(Vec::new()) }
    }

    /// Adds an attachment to the end of the list.
    ///
    /// The attachment has to be [`Dynamic`]. For a value that implements
    /// `Display` and `Debug`, you can use `value.into()`. For other
    /// attachments, use [`ReportAttachment::into_dynamic`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn push(&mut self, attachment: ReportAttachment<Dynamic, T>) {
        // SAFETY:
        // 1. From the invariants of the `ReportAttachment` we know that `T` is either
        //    `Local` or `SendSync`.
        // 2. If `T = Local`, then this is trivially true. If `T = SendSync`, then the
        //    safety requirement is upheld because we are adding an attachment that
        //    already has the `SendSync` marker.
        let raw = unsafe { self.as_raw_mut() };

        raw.push(attachment.into_raw())
    }

    /// Removes the last attachment and returns it, or returns `None` if the
    /// list is empty.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn pop(&mut self) -> Option<ReportAttachment<Dynamic, T>> {
        // SAFETY:
        // 1. We are only popping from the collection. If this was non-empty, then we
        //    already know that `T` is either `Local` or `SendSync`, and if it was
        //    empty, then it still is after this operation.
        // 2. We are only removing an attachment.
        let raw = unsafe { self.as_raw_mut() };

        let attachment = raw.pop()?;

        // SAFETY:
        // 1. `A=Dynamic`, so this is trivially true.
        // 2. Guaranteed by the invariants of this type.
        // 3. `A=Dynamic`, so this is trivially true.
        // 4. If `T=Local`, then this is trivially true. If `T=SendSync`, then the
        //    safety requirement is upheld because the collection invariant guarantees
        //    this.
        let attachment = unsafe {
            // @add-unsafe-context: Dynamic
            ReportAttachment::<Dynamic, T>::from_raw(attachment)
        };

        Some(attachment)
    }

    /// Returns the number of attachments.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn len(&self) -> usize {
        self.as_raw().len()
    }

    /// Returns the attachment at the given index, or `None` if the index is out
    /// of bounds.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn get(&self, index: usize) -> Option<ReportAttachmentRef<'_, Dynamic>> {
        let raw = self.as_raw().get(index)?.as_ref();

        // SAFETY:
        // 1. `A=Dynamic`, so this is trivially true.
        // 2. `A=Dynamic`, so this is trivially true.
        let attachment = unsafe {
            // @add-unsafe-context: Dynamic
            ReportAttachmentRef::<Dynamic>::from_raw(raw)
        };

        Some(attachment)
    }

    /// Returns `true` if there are no attachments.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.as_raw().is_empty()
    }

    /// Returns an iterator over references to the attachments.
    ///
    /// See [`ReportAttachmentRef`] for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn iter(&self) -> ReportAttachmentsIter<'_> {
        ReportAttachmentsIter::from_raw(self.as_raw().iter())
    }

    /// Returns an iterator over mutable references to the attachments.
    ///
    /// # Examples
    ///
    /// Replacing long attachments:
    ///
    /// ```
    /// use rootcause::prelude::*;
    ///
    /// let mut report: Report = report!("Unexpected response").attach("<html>".repeat(1000));
    /// for mut attachment in report.attachments_mut().iter_mut() {
    ///     if let Some(text) = attachment.downcast_inner_mut::<String>() {
    ///         if text.len() > 1000 {
    ///             *text = format!("({} bytes)", text.len());
    ///         }
    ///     }
    /// }
    /// assert!(report.to_string().ends_with("╰ (6000 bytes)\n"));
    /// ```
    pub fn iter_mut(&mut self) -> ReportAttachmentsIterMut<'_> {
        // SAFETY:
        // 1. The iterator does not allow structural mutation of the collection
        //    (adding/removing elements). `Vec::iter_mut()` only provides mutable access
        //    to existing elements, not the ability to change the vector's length.
        // 2. The iterator yields `ReportAttachmentMut<'_, Dynamic>` which only allows
        //    in-place mutation of attachment data through methods like `inner_mut()`.
        //    It does not expose any way to replace an entire attachment with a
        //    different type, so the `Send + Sync` invariant (when `T = SendSync`) is
        //    preserved.
        let raw = unsafe {
            // @add-unsafe-context: rootcause_internals::RawAttachmentMut
            // @add-unsafe-context: rootcause_internals::RawAttachment
            // @add-unsafe-context: ReportAttachment
            // @add-unsafe-context: ReportAttachmentsIterMut
            // @add-unsafe-context: crate::report_attachment::ReportAttachmentMut
            self.as_raw_mut()
        };
        ReportAttachmentsIterMut::from_raw(raw.iter_mut())
    }

    /// Converts the thread safety to [`Local`], without copying the
    /// attachments.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn into_local(self) -> ReportAttachments<Local> {
        let raw = self.into_raw();

        // SAFETY:
        // 1. `T=Local`, so this is trivially true.
        // 2. `T=Local`, so this is trivially true.
        unsafe { ReportAttachments::<Local>::from_raw(raw) }
    }

    /// Returns the same list as a reference with the thread safety [`Local`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn as_local(&self) -> &ReportAttachments<Local> {
        let raw = self.as_raw();

        // SAFETY:
        // 1. `T=Local`, so this is trivially true.
        // 2. `T=Local`, so this is trivially true.
        unsafe { ReportAttachments::<Local>::from_raw_ref(raw) }
    }
}

impl ReportAttachments<SendSync> {
    /// Like [`ReportAttachments::new`], but the thread safety is always
    /// [`SendSync`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn new_sendsync() -> Self {
        Self::new()
    }
}

impl ReportAttachments<Local> {
    /// Like [`ReportAttachments::new`], but the thread safety is always
    /// [`Local`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[must_use]
    pub fn new_local() -> Self {
        Self::new()
    }
}

impl Default for ReportAttachments<SendSync> {
    fn default() -> Self {
        Self::new_sendsync()
    }
}

impl Default for ReportAttachments<Local> {
    fn default() -> Self {
        Self::new_local()
    }
}

impl<T> Unpin for ReportAttachments<T> {}

impl From<ReportAttachments<SendSync>> for ReportAttachments<Local> {
    fn from(attachments: ReportAttachments<SendSync>) -> Self {
        attachments.into_local()
    }
}

impl<A: ?Sized, T> From<Vec<ReportAttachment<A, T>>> for ReportAttachments<T> {
    fn from(attachments: Vec<ReportAttachment<A, T>>) -> Self {
        attachments.into_iter().collect()
    }
}

impl<const N: usize, A: ?Sized, T> From<[ReportAttachment<A, T>; N]> for ReportAttachments<T> {
    fn from(attachments: [ReportAttachment<A, T>; N]) -> Self {
        attachments.into_iter().collect()
    }
}

// SAFETY:
// The invariants of the `ReportAttachments` type guarantees that all
// attachments are `Send + Sync` so the collection itself can safely implement
// `Send` and `Sync`.
unsafe impl Send for ReportAttachments<SendSync> {}

// SAFETY:
// The invariants of the `ReportAttachments` type guarantees that all
// attachments are `Send + Sync` so the collection itself can safely implement
// `Send` and `Sync`.
unsafe impl Sync for ReportAttachments<SendSync> {}

impl<T> IntoIterator for ReportAttachments<T> {
    type IntoIter = ReportAttachmentsIntoIter<T>;
    type Item = ReportAttachment<Dynamic, T>;

    fn into_iter(self) -> ReportAttachmentsIntoIter<T> {
        let raw = self.into_raw().into_iter();

        // SAFETY:
        // 1. Guaranteed by the invariants of this type.
        // 2. Guaranteed by the invariants of this type.
        unsafe { ReportAttachmentsIntoIter::from_raw(raw) }
    }
}

impl<'a, T> IntoIterator for &'a ReportAttachments<T> {
    type IntoIter = ReportAttachmentsIter<'a>;
    type Item = ReportAttachmentRef<'a, Dynamic>;

    fn into_iter(self) -> ReportAttachmentsIter<'a> {
        self.iter()
    }
}

impl<'a, T> IntoIterator for &'a mut ReportAttachments<T> {
    type IntoIter = ReportAttachmentsIterMut<'a>;
    type Item = ReportAttachmentMut<'a, Dynamic>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

impl<A: ?Sized, T> Extend<ReportAttachment<A, T>> for ReportAttachments<T> {
    fn extend<I: IntoIterator<Item = ReportAttachment<A, T>>>(&mut self, iter: I) {
        for report in iter {
            self.push(report.into_dynamic());
        }
    }
}

impl<A: ?Sized, T> FromIterator<ReportAttachment<A, T>> for ReportAttachments<T> {
    fn from_iter<I: IntoIterator<Item = ReportAttachment<A, T>>>(iter: I) -> Self {
        let mut siblings = ReportAttachments::new();
        siblings.extend(iter);
        siblings
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn test_attachments_send_sync() {
        static_assertions::assert_impl_all!(ReportAttachments<SendSync>: Send, Sync);
        static_assertions::assert_not_impl_any!(ReportAttachments<Local>: Send, Sync);
    }

    #[test]
    fn test_attachments_unpin() {
        static_assertions::assert_impl_all!(ReportAttachments<SendSync>: Unpin);
        static_assertions::assert_impl_all!(ReportAttachments<Local>: Unpin);
    }

    #[test]
    fn test_attachments_copy_clone() {
        static_assertions::assert_not_impl_any!(ReportAttachments<SendSync>: Copy, Clone);
        static_assertions::assert_not_impl_any!(ReportAttachments<Local>: Copy, Clone);
    }
}
