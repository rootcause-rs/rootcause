//! Lists of attachments.
//!
//! [`ReportAttachments`] is the type of the attachments of a report. You get it
//! from [`Report::attachments`] and [`Report::attachments_mut`]. See
//! [`report_attachment`](mod@crate::report_attachment) for how to work with a
//! single attachment.
//!
//! To add a list to an existing report, use
//! `report.attachments_mut().extend(list)`. To create a report with a list, use
//! [`Report::from_parts`].
//!
//! [`Report::attachments`]: crate::Report::attachments
//! [`Report::attachments_mut`]: crate::Report::attachments_mut
//! [`Report::from_parts`]: crate::Report::from_parts

mod iter;
mod owned;

pub use self::{
    iter::{ReportAttachmentsIntoIter, ReportAttachmentsIter, ReportAttachmentsIterMut},
    owned::ReportAttachments,
};
