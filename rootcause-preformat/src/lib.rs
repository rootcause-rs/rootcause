#![cfg_attr(not(doc), no_std)]
#![deny(
    missing_docs,
    elided_lifetimes_in_paths,
    unsafe_code,
    rustdoc::invalid_rust_codeblocks,
    rustdoc::broken_intra_doc_links,
    missing_copy_implementations,
    unused_doc_comments
)]
// Extra checks on nightly
#![cfg_attr(nightly_extra_checks, feature(rustdoc_missing_doc_code_examples))]
#![cfg_attr(nightly_extra_checks, deny(rustdoc::missing_doc_code_examples))]

//! Converts [`rootcause`] reports to reports that only contain strings.
//!
//! This is useful to:
//!
//! - Send a [`Local`] report to another thread. The report that `preformat`
//!   returns is always `Send + Sync`.
//! - Modify a [`Cloneable`] report. A preformatted report is a new report, so
//!   it is always [`Mutable`].
//! - Keep the text of the values as it is now. For example, the spans of
//!   `rootcause-tracing` are formatted when a report is printed, so they can
//!   contain values that were recorded after the error.
//!
//! The result is still a report, so you can add context and attachments to it,
//! and return it with `?`. It has the same structure as the original one, and
//! the same output with `{}` and `{:?}`. The values themselves are lost, so
//! code can no longer search for a specific type of error.
//!
//! # Examples
//!
//! ```
//! use std::{rc::Rc, thread};
//!
//! use rootcause::{markers::Local, prelude::*};
//! use rootcause_preformat::{PreformatReportExt, PreformattedContext};
//!
//! let script: Rc<str> = "backup.lua".into();
//! let report: Report<_, _, Local> = report!("The script failed").into_local().attach(script);
//!
//! let preformatted: Report<PreformattedContext> = report.preformat();
//! assert_eq!(preformatted.to_string(), report.to_string());
//!
//! // `report` cannot be sent to another thread, because it contains an `Rc`
//! thread::spawn(move || eprintln!("{preformatted}")).join().unwrap();
//! ```
//!
//! # Choosing a method
//!
//! | Method                       | Preformats                   | Result                                                       |
//! | ---------------------------- | ---------------------------- | ------------------------------------------------------------ |
//! | [`preformat`]                | The whole report             | A new report                                                 |
//! | [`preformat`][attachment]    | A single attachment          | A new attachment                                             |
//! | [`context_transform_nested`] | Only the context at the root | A new context, with the old one as a child                   |
//! | [`preformat_root`]           | Only the context at the root | The original context, and the report with a preformatted one |
//!
//! [`preformat`] also works on references to reports and attachments. The other
//! two methods need a [`Mutable`] report, and [`context_transform_nested`] also
//! works on a `Result`.
//!
//! If your own error type contains the original error, such as
//! `BackupError::Write(io::Error)`, use [`context_transform_nested`]. It moves
//! the error into your type, and keeps a preformatted version of it in the
//! report.
//!
//! [`Local`]: rootcause::markers::Local
//! [`Cloneable`]: rootcause::markers::Cloneable
//! [`Mutable`]: rootcause::markers::Mutable
//! [`preformat`]: PreformatReportExt::preformat
//! [attachment]: PreformatAttachmentExt::preformat
//! [`context_transform_nested`]: ContextTransformNestedExt::context_transform_nested
//! [`preformat_root`]: PreformatRootExt::preformat_root

extern crate alloc;

use rootcause::{
    Report, ReportMut, ReportRef, handlers,
    hooks::attachment_formatter::AttachmentParent,
    markers::{self, Mutable, ReportOwnershipMarker, SendSync},
    report_attachment::{ReportAttachment, ReportAttachmentMut, ReportAttachmentRef},
};

mod preformatted;

pub use preformatted::{PreformattedAttachment, PreformattedContext};

/// Preformats a whole report.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
pub trait PreformatReportExt {
    /// Creates a preformatted copy of the report, its children and all
    /// attachments.
    ///
    /// This does not run the [report creation
    /// hooks](rootcause::hooks::report_creation), so the copy has the same
    /// source locations as the original.
    ///
    /// # Examples
    ///
    /// Adding an attachment to a report that has several owners:
    ///
    /// ```
    /// use rootcause::{markers::Cloneable, prelude::*};
    /// use rootcause_preformat::{PreformatReportExt, PreformattedContext};
    ///
    /// let shared: Report<_, Cloneable> = report!("The upload failed").into_cloneable();
    ///
    /// let for_support: Report<PreformattedContext> = shared.preformat().attach("ticket: 118");
    /// assert!(for_support.to_string().contains("ticket: 118"));
    /// assert!(!shared.to_string().contains("ticket: 118"));
    /// ```
    #[track_caller]
    #[must_use]
    fn preformat(&self) -> Report<PreformattedContext, Mutable, SendSync>;
}

/// Preformats a single attachment.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
pub trait PreformatAttachmentExt {
    /// Creates a preformatted copy of the attachment.
    ///
    /// # Examples
    ///
    /// Keeping only the attachments of a report:
    ///
    /// ```
    /// use rootcause::{prelude::*, report_attachments::ReportAttachments};
    /// use rootcause_preformat::PreformatAttachmentExt;
    ///
    /// let report: Report = report!("The upload failed").attach("size: 3 MB");
    /// let details: ReportAttachments = report
    ///     .attachments()
    ///     .iter()
    ///     .map(|attachment| attachment.preformat())
    ///     .collect();
    /// assert_eq!(details.get(1).unwrap().to_string(), "size: 3 MB");
    /// ```
    #[track_caller]
    #[must_use]
    fn preformat(&self) -> ReportAttachment<PreformattedAttachment, SendSync>;
}

impl<A: ?Sized, T> PreformatAttachmentExt for ReportAttachment<A, T> {
    fn preformat(&self) -> ReportAttachment<PreformattedAttachment, SendSync> {
        self.as_ref().preformat()
    }
}

impl<'a, A: ?Sized> PreformatAttachmentExt for ReportAttachmentMut<'a, A> {
    fn preformat(&self) -> ReportAttachment<PreformattedAttachment, SendSync> {
        self.as_ref().preformat()
    }
}

impl<'a, A: ?Sized> PreformatAttachmentExt for ReportAttachmentRef<'a, A> {
    fn preformat(&self) -> ReportAttachment<PreformattedAttachment, SendSync> {
        ReportAttachment::new_custom::<preformatted::PreformattedHandler>(
            PreformattedAttachment::new_from_attachment(*self, None),
        )
    }
}

/// Preformats the context at the root, and returns the original one.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
pub trait PreformatRootExt<C, T>: Sized {
    /// Returns the context, and the report with a preformatted context in its
    /// place.
    ///
    /// This is useful if you need the original value for something else, but
    /// still want to print the report. The children and attachments are not
    /// changed. If you want to use the context to create a new one,
    /// [`context_transform_nested`] is simpler.
    ///
    /// [`context_transform_nested`]: ContextTransformNestedExt::context_transform_nested
    ///
    /// # Examples
    ///
    /// ```
    /// use std::io;
    ///
    /// use rootcause::prelude::*;
    /// use rootcause_preformat::{PreformatRootExt, PreformattedContext};
    ///
    /// let report: Report<io::Error> = report!(io::Error::other("The disk is full"));
    /// let (error, report): (io::Error, Report<PreformattedContext>) = report.preformat_root();
    /// assert_eq!(error.to_string(), "The disk is full");
    /// assert!(report.to_string().contains("The disk is full"));
    /// ```
    #[track_caller]
    #[must_use]
    fn preformat_root(self) -> (C, Report<PreformattedContext, Mutable, T>)
    where
        PreformattedContext: markers::ObjectMarkerFor<T>;
}

/// Uses the context of a report to create a new context above it.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
pub trait ContextTransformNestedExt<C, T>: Sized {
    /// The converted type, which is a [`Report`], or a `Result` that contains
    /// one.
    type Output<D: 'static>;

    /// Adds a new context that is created from the current one.
    ///
    /// The current context is moved into the closure, so the report keeps a
    /// preformatted version of it. The new context gets its own source
    /// location, because this runs the [report creation
    /// hooks](rootcause::hooks::report_creation).
    ///
    /// There are two similar methods in rootcause:
    ///
    /// - [`context`](rootcause::Report::context) adds a context without
    ///   changing the current one.
    /// - [`context_transform`](rootcause::Report::context_transform) replaces
    ///   the current context, and does not add a source location.
    ///
    /// See [`context_methods.rs`] for a comparison of these two.
    ///
    /// [`context_methods.rs`]: https://github.com/rootcause-rs/rootcause/blob/main/examples/context_methods.rs
    ///
    /// # Examples
    ///
    /// ```
    /// use std::io;
    ///
    /// use rootcause::prelude::*;
    /// use rootcause_preformat::ContextTransformNestedExt;
    ///
    /// #[derive(Debug, thiserror::Error)]
    /// enum BackupError {
    ///     #[error("The backup could not be written")]
    ///     Write(io::Error),
    /// }
    ///
    /// let report: Report<io::Error> = report!(io::Error::other("The disk is full"));
    /// let report: Report<BackupError> = report.context_transform_nested(BackupError::Write);
    /// println!("{report}");
    /// # let output = report.to_string();
    /// # assert!(output.contains("● The backup could not be written"));
    /// # assert!(output.contains("● The disk is full"));
    /// ```
    #[track_caller]
    #[must_use]
    fn context_transform_nested<F, D>(self, f: F) -> Self::Output<D>
    where
        F: FnOnce(C) -> D,
        D: markers::ObjectMarkerFor<T> + core::fmt::Display + core::fmt::Debug,
        PreformattedContext: markers::ObjectMarkerFor<T>;
}

impl<C: ?Sized, O, T> PreformatReportExt for Report<C, O, T>
where
    O: ReportOwnershipMarker,
{
    fn preformat(&self) -> Report<PreformattedContext, Mutable, SendSync> {
        self.as_ref().preformat()
    }
}

impl<'a, C: ?Sized, T> PreformatReportExt for ReportMut<'a, C, T> {
    fn preformat(&self) -> Report<PreformattedContext, Mutable, SendSync> {
        self.as_ref().preformat()
    }
}

impl<'a, C: ?Sized, O, T> PreformatReportExt for ReportRef<'a, C, O, T> {
    fn preformat(&self) -> Report<PreformattedContext, Mutable, SendSync> {
        let preformatted_context = PreformattedContext::new_from_context(*self);
        let parent = self.into_dynamic().into_uncloneable().into_local();
        Report::from_parts_unhooked::<preformatted::PreformattedHandler>(
            preformatted_context,
            self.children()
                .iter()
                .map(|sub_report| sub_report.preformat())
                .collect(),
            self.attachments()
                .iter()
                .enumerate()
                .map(|(index, attachment)| {
                    let parent = AttachmentParent::new(parent, index);
                    ReportAttachment::new_custom::<preformatted::PreformattedHandler>(
                        PreformattedAttachment::new_from_attachment(attachment, Some(parent)),
                    )
                    .into_dynamic()
                })
                .collect(),
        )
    }
}

impl<C, T> PreformatRootExt<C, T> for Report<C, Mutable, T> {
    fn preformat_root(self) -> (C, Report<PreformattedContext, Mutable, T>)
    where
        PreformattedContext: markers::ObjectMarkerFor<T>,
    {
        let preformatted = PreformattedContext::new_from_context(self.as_ref());
        let (context, children, attachments) = self.into_parts();

        (
            context,
            Report::from_parts_unhooked::<preformatted::PreformattedHandler>(
                preformatted,
                children,
                attachments,
            ),
        )
    }
}

impl<C, T> ContextTransformNestedExt<C, T> for Report<C, Mutable, T> {
    type Output<D: 'static> = Report<D, Mutable, T>;

    fn context_transform_nested<F, D>(self, f: F) -> Report<D, Mutable, T>
    where
        F: FnOnce(C) -> D,
        D: markers::ObjectMarkerFor<T> + core::fmt::Display + core::fmt::Debug,
        PreformattedContext: markers::ObjectMarkerFor<T>,
    {
        let (context, report) = self.preformat_root();
        report.context_custom::<handlers::Display, _>(f(context))
    }
}

impl<V, C, T> ContextTransformNestedExt<C, T> for Result<V, Report<C, Mutable, T>> {
    type Output<D: 'static> = Result<V, Report<D, Mutable, T>>;

    fn context_transform_nested<F, D>(self, f: F) -> Result<V, Report<D, Mutable, T>>
    where
        F: FnOnce(C) -> D,
        D: markers::ObjectMarkerFor<T> + core::fmt::Display + core::fmt::Debug,
        PreformattedContext: markers::ObjectMarkerFor<T>,
    {
        match self {
            Ok(value) => Ok(value),
            Err(report) => {
                let (context, report) = report.preformat_root();
                Err(report.context_custom::<handlers::Display, _>(f(context)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::format;
    use core::any::TypeId;

    use rootcause::{
        ReportRef,
        markers::{Local, Mutable, SendSync, Uncloneable},
        prelude::*,
        report_attachment::ReportAttachment,
    };

    use super::*;

    #[derive(Debug)]
    struct DemoError(u32);

    impl core::fmt::Display for DemoError {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            write!(f, "demo {}", self.0)
        }
    }

    #[derive(Debug)]
    struct Wrapper(#[allow(dead_code)] DemoError);

    impl core::fmt::Display for Wrapper {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            write!(f, "wrapper")
        }
    }

    #[test]
    fn test_preformat() {
        #[derive(Default)]
        struct NonSendSyncError(core::cell::Cell<()>);
        let non_send_sync_error = NonSendSyncError::default();
        let report = report!(non_send_sync_error);
        let report_ref: ReportRef<'_, NonSendSyncError, Uncloneable, Local> = report.as_ref();
        let preformatted: Report<PreformattedContext, Mutable, SendSync> = report_ref.preformat();
        assert_eq!(format!("{report}"), format!("{preformatted}"));
    }

    #[test]
    fn test_preformat_keeps_source_chain() {
        #[derive(Debug)]
        struct Outer(core::fmt::Error);
        impl core::fmt::Display for Outer {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "outer")
            }
        }
        impl core::error::Error for Outer {
            fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
                Some(&self.0)
            }
        }

        let report = report!(Outer(core::fmt::Error)).attach("attachment");
        let display = format!("{report}");
        assert!(display.contains("Caused by:"));
        assert_eq!(format!("{}", report.preformat()), display);
        assert_eq!(format!("{:?}", report.preformat()), format!("{report:?}"));
        assert_eq!(format!("{}", report.preformat().preformat()), display);
    }

    #[test]
    fn test_preformat_root_extracts_typed_context() {
        let report: Report<DemoError> = report!(DemoError(7)).attach("ctx-detail");
        let display_before = format!("{report}");
        let attachments_before = report.attachments().len();

        let (context, preformatted) = report.preformat_root();

        assert_eq!(context.0, 7);
        assert_eq!(format!("{preformatted}"), display_before);
        assert_eq!(
            preformatted.current_context().original_type_id(),
            TypeId::of::<DemoError>(),
        );
        assert_eq!(preformatted.attachments().len(), attachments_before);
    }

    #[test]
    fn test_context_transform_nested_on_report() {
        let inner: Report<DemoError> = report!(DemoError(3));

        let outer: Report<Wrapper> = inner.context_transform_nested(Wrapper);

        assert_eq!(outer.current_context_type_id(), TypeId::of::<Wrapper>());
        assert_eq!(outer.iter_sub_reports().count(), 1);
        let child = outer.children().get(0).unwrap();
        assert_eq!(
            child.current_context_type_id(),
            TypeId::of::<PreformattedContext>(),
        );
        let child_typed = child
            .downcast_report::<PreformattedContext>()
            .expect("child should be PreformattedContext");
        assert_eq!(
            child_typed.current_context().original_type_id(),
            TypeId::of::<DemoError>(),
        );
    }

    #[test]
    fn test_context_transform_nested_on_result_ok_passes_through() {
        let ok: Result<i32, Report<DemoError>> = Ok(42);
        let mapped: Result<i32, Report<Wrapper>> = ok.context_transform_nested(Wrapper);
        assert_eq!(mapped.unwrap(), 42);
    }

    #[test]
    fn test_context_transform_nested_on_result_err_wraps() {
        let err: Result<i32, Report<DemoError>> = Err(report!(DemoError(9)));
        let mapped: Result<i32, Report<Wrapper>> = err.context_transform_nested(Wrapper);

        let outer = mapped.unwrap_err();
        assert_eq!(outer.current_context_type_id(), TypeId::of::<Wrapper>());
        assert_eq!(outer.iter_sub_reports().count(), 1);
        let child = outer.children().get(0).unwrap();
        let child_typed = child
            .downcast_report::<PreformattedContext>()
            .expect("child should be PreformattedContext");
        assert_eq!(
            child_typed.current_context().original_type_id(),
            TypeId::of::<DemoError>(),
        );
    }

    #[test]
    fn test_preformat_attachment_owned_ref_mut() {
        let mut attachment = ReportAttachment::new_sendsync(42u32);
        let display = format!("{}", attachment.format_inner());
        let debug = format!("{:?}", attachment.format_inner());

        let from_owned = attachment.preformat();
        let from_ref = attachment.as_ref().preformat();
        let from_mut = attachment.as_mut().preformat();

        for preformatted in [&from_owned, &from_ref, &from_mut] {
            assert_eq!(format!("{}", preformatted.format_inner()), display);
            assert_eq!(format!("{:?}", preformatted.format_inner()), debug);
            assert_eq!(preformatted.inner().original_type_id(), TypeId::of::<u32>(),);
        }
    }
}

/// Compiles and runs the examples in the README.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
