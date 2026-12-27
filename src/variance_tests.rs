//! Checks that our types are invariant in their context or attachment type.
//!
//! `for<'a> fn(&'a str)` is a subtype of `fn(&'static str)`, but the two have
//! different `TypeId`s. If our types were covariant, then safe code could store
//! a value of one of these types and access it as the other.

macro_rules! assert_invariant {
    ($name:ident, $ty:literal) => {
        /// ```compile_fail,E0308
        /// use rootcause::{prelude::*, report_attachment::*, report_collection::*};
        /// type General = for<'a> fn(&'a str);
        /// type Specific = fn(&'static str);
        #[doc = concat!(" fn convert(x: ", $ty, "General>) -> ", $ty, "Specific> { x }")]
        /// ```
        ///
        /// The same code has to compile when the types match. Otherwise the
        /// test above could be failing for an unrelated reason.
        ///
        /// ```
        /// use rootcause::{prelude::*, report_attachment::*, report_collection::*};
        /// type General = for<'a> fn(&'a str);
        #[doc = concat!(" fn convert(x: ", $ty, "General>) -> ", $ty, "General> { x }")]
        /// ```
        struct $name;
    };
}

assert_invariant!(ReportOwned, "Report<");
assert_invariant!(ReportRef, "rootcause::ReportRef<'static, ");
assert_invariant!(ReportMut, "rootcause::ReportMut<'static, ");
assert_invariant!(AttachmentOwned, "ReportAttachment<");
assert_invariant!(AttachmentRef, "ReportAttachmentRef<'static, ");
assert_invariant!(AttachmentMut, "ReportAttachmentMut<'static, ");
assert_invariant!(Collection, "ReportCollection<");
assert_invariant!(CollectionIter, "ReportCollectionIter<'static, ");
assert_invariant!(CollectionIntoIter, "ReportCollectionIntoIter<");
