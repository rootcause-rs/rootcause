//! Single attachments of a report.
//!
//! To add an attachment to a report, use [`attach`]. You only need the types in
//! this module to:
//!
//! - Read or modify the attachments of a report. [`Report::attachments`]
//!   returns them as [`ReportAttachmentRef`], and [`Report::attachments_mut`]
//!   as [`ReportAttachmentMut`].
//! - Create an attachment before you have the report. Use [`ReportAttachment`]
//!   or the [`report_attachment!`] macro.
//! - Implement an
//!   [`AttachmentFormatterHook`](crate::hooks::attachment_formatter::AttachmentFormatterHook).
//!
//! # Examples
//!
//! An attachment keeps its type, so you can search for it and use its value.
//! [`Report::attachments`] only returns the attachments of the root, so this
//! example also searches the children:
//!
//! ```
//! use rootcause::prelude::*;
//!
//! #[derive(Debug, derive_more::Display)]
//! #[display("{_0} bytes missing")]
//! struct MissingSpace(u64);
//!
//! fn missing_space(report: &Report) -> Option<u64> {
//!     report
//!         .iter_reports()
//!         .flat_map(|node| node.attachments())
//!         .find_map(|attachment| attachment.downcast_inner::<MissingSpace>())
//!         .map(|missing| missing.0)
//! }
//!
//! let report: Report = report!("Disk is full")
//!     .attach(MissingSpace(2048))
//!     .context("Backup failed")
//!     .into_dynamic();
//! assert_eq!(missing_space(&report), Some(2048));
//! ```
//!
//! # Type parameters
//!
//! The first type parameter is the type of the value, or [`Dynamic`] if it is
//! not known at compile time. The attachments of a report are always
//! [`Dynamic`]. Use one of the `downcast_*` methods to get the value.
//!
//! The type has to match exactly. For example, `attach("a")` stores a `&'static
//! str`, and `attach(format!("a"))` stores a `String`. If a downcast does not
//! find your attachment, check [`ReportAttachmentRef::inner_type_name`].
//!
//! [`ReportAttachment`] also has a parameter for the thread safety, which works
//! as for [`Report`]. See [`markers`](crate::markers) for details.
//!
//! # Formatting
//!
//! Each attachment has a [handler](crate::handlers), which is chosen when the
//! attachment is created. Hooks can override it, see
//! [`attachment_formatter`](crate::hooks::attachment_formatter).
//!
//! [`attach`]: crate::prelude::ResultExt::attach
//! [`Report`]: crate::Report
//! [`Report::attachments`]: crate::Report::attachments
//! [`Report::attachments_mut`]: crate::Report::attachments_mut
//! [`report_attachment!`]: crate::report_attachment!
//! [`Dynamic`]: crate::markers::Dynamic

mod mut_;
mod owned;
mod ref_;

pub use self::{mut_::ReportAttachmentMut, owned::ReportAttachment, ref_::ReportAttachmentRef};
