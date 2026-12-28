//! Lists of reports.
//!
//! A [`ReportCollection`] contains reports that do not have a common parent
//! yet, for example the errors of several operations. It is also the type of
//! the children of a report.
//!
//! - To collect all errors of an iterator, use
//!   [`IteratorExt::collect_reports`].
//! - To collect errors in a loop, use [`ReportCollection::push`]. See
//!   [`ReportCollection::is_empty`] for an example.
//! - To combine the errors into a single report, use
//!   [`ReportCollection::context`]. You can also call [`context`] on a `Result`
//!   that contains a collection.
//!
//! [`IteratorExt::collect_reports`]: crate::prelude::IteratorExt::collect_reports
//! [`context`]: crate::prelude::ResultExt::context

mod iter;
mod owned;

pub use self::{
    iter::{ReportCollectionIntoIter, ReportCollectionIter},
    owned::ReportCollection,
};
