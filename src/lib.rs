#![cfg_attr(not(doc), no_std)]
#![deny(
    missing_docs,
    elided_lifetimes_in_paths,
    clippy::alloc_instead_of_core,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::missing_safety_doc,
    clippy::undocumented_unsafe_blocks,
    clippy::multiple_unsafe_ops_per_block,
    clippy::as_ptr_cast_mut,
    clippy::ptr_as_ptr,
    rustdoc::invalid_rust_codeblocks,
    rustdoc::broken_intra_doc_links,
    missing_copy_implementations,
    unused_doc_comments
)]
// Extra checks on nightly
#![cfg_attr(nightly_extra_checks, feature(rustdoc_missing_doc_code_examples))]
#![cfg_attr(nightly_extra_checks, deny(rustdoc::missing_doc_code_examples))]
// Make docs.rs generate better docs
#![cfg_attr(docsrs, feature(doc_cfg))]

//! Error reports with typed contexts, attachments and multiple causes.
//!
//! <img src="https://github.com/rootcause-rs/rootcause/raw/main/rootcause.png" width="192">
//!
//! A [`Report`] contains an error, details about it, and the errors that caused
//! it. You can use it like [`anyhow::Error`], as one error type for a whole
//! application, or like [`error_stack::Report`], where the type of the error is
//! part of the function signature. A [`Report`] has the size of a pointer, so
//! `Result<T, Report>` stays small.
//!
//! ```
//! use std::fs;
//!
//! use rootcause::prelude::*;
//!
//! fn count_users(path: &str) -> Result<usize, Report> {
//!     let users: String = fs::read_to_string(path)
//!         .attach(format!("path: {path}"))
//!         .context("Failed to read the user list")?;
//!     Ok(users.lines().count())
//! }
//!
//! fn main() {
//!     if let Err(report) = count_users("users.txt") {
//!         eprintln!("{report}");
//! #         let output = report.to_string();
//! #         assert!(output.starts_with("\n ● Failed to read the user list\n"));
//! #         assert!(output.contains(" ╰ path: users.txt\n"));
//!     }
//! }
//! ```
//!
//! This prints:
//!
//! ```text
//!  ● Failed to read the user list
//!  ├ src/main.rs:8
//!  │
//!  ● No such file or directory (os error 2)
//!  ├ src/main.rs:7
//!  ╰ path: users.txt
//! ```
//!
//! # Structure of a report
//!
//! A report is a tree. Calling [`context`] creates a new root, and the original
//! report becomes its child. Each node has:
//!
//! - A context, which is an error or a message. It can be any type that is
//!   `'static`, and does not have to implement [`Error`](core::error::Error).
//! - Attachments, which are details about the error. By default, one of them is
//!   the source location where the node was created.
//! - Children, which are the reports that caused the error. There is more than
//!   one if several operations failed, such as the attempts of a retry loop.
//!
//! Contexts and attachments keep their types, so you can find a specific error in
//! a report and read its fields.
//!
//! # Common tasks
//!
//! - Create a report: use the [`report!`] and [`bail!`] macros. The `?` operator
//!   also converts any type that implements [`Error`](core::error::Error).
//! - Add information to an error: use [`context`] and [`attach`] on a `Result`. For
//!   an `Option`, import [`OptionExt`], which is not in the prelude. It adds the
//!   `context` methods.
//! - Return all errors instead of only the first: use [`collect_reports`] on an
//!   iterator, or add the reports to a [`ReportCollection`].
//! - Handle a specific error: use [`Report::downcast_current_context`] for the
//!   root, or [`Report::iter_downcast_context`] for the whole tree. Both require a
//!   `Report<Dynamic>`, so use [`Report::into_dynamic`] first if the report has
//!   another context type.
//! - Return a report from `main`: use [`MainReport`]. A [`Report`] would be
//!   printed with its `Debug` output.
//! - Convert to and from the errors of other libraries: see [`compat`].
//! - Change how one context or attachment is formatted: use a
//!   [handler](crate::handlers).
//! - Change how all reports are formatted, or add an attachment to all of them:
//!   install [hooks].
//!
//! The [examples directory] has a complete program for most of these. Start with
//! [`basic.rs`].
//!
//! # Report type parameters
//!
//! [`Report`] has three type parameters, and the defaults work for most code. The
//! first one is the type of the context at the root. It defaults to [`Dynamic`],
//! which means that the context can be of any type. Specify it if the caller needs
//! to handle the error:
//!
//! ```
//! use rootcause::prelude::*;
//!
//! #[derive(Debug, thiserror::Error)]
//! enum LoginError {
//!     #[error("Wrong password")]
//!     WrongPassword,
//!     #[error("The account is locked")]
//!     Locked,
//! }
//!
//! fn log_in(password: &str) -> Result<(), Report<LoginError>> {
//!     if password != "hunter2" {
//!         bail!(LoginError::WrongPassword);
//!     }
//!     Ok(())
//! }
//!
//! let report: Report<LoginError> = log_in("123456").unwrap_err();
//! let ask_again: bool = match report.current_context() {
//!     LoginError::WrongPassword => true,
//!     LoginError::Locked => false,
//! };
//! assert!(ask_again);
//! ```
//!
//! The other two decide whether the report can be modified or cloned, and whether
//! it can be sent to other threads. See [`markers`] for all of the options.
//!
//! # Features
//!
//! The crate is `no_std`, but requires `alloc`. These features enable conversions
//! to and from other libraries:
//!
//! - `compat-anyhow1`: [`anyhow`] 1.x
//! - `compat-error-stack08`: [`error-stack`] 0.8.x
//! - `compat-eyre06`: [`eyre`] 0.6.x
//!
//! # Companion crates
//!
//! - [`rootcause-backtrace`] has a hook that adds a backtrace to each report.
//! - [`rootcause-tracing`] has a hook that adds the current [`tracing`] spans.
//! - [`rootcause-preformat`] converts any report to one that can be modified and
//!   sent to other threads, by formatting its contexts and attachments as strings.
//!
//! # Acknowledgements
//!
//! This library is inspired by [`anyhow`], [`thiserror`] and [`error-stack`].
//!
//! [`Dynamic`]: crate::markers::Dynamic
//! [`context`]: crate::prelude::ResultExt::context
//! [`attach`]: crate::prelude::ResultExt::attach
//! [`OptionExt`]: crate::option_ext::OptionExt
//! [`collect_reports`]: crate::prelude::IteratorExt::collect_reports
//! [`ReportCollection`]: crate::report_collection::ReportCollection
//! [`MainReport`]: crate::compat::MainReport
//! [examples directory]: https://github.com/rootcause-rs/rootcause/tree/main/examples
//! [`basic.rs`]: https://github.com/rootcause-rs/rootcause/blob/main/examples/basic.rs
//! [`anyhow`]: https://docs.rs/anyhow/1
//! [`anyhow::Error`]: https://docs.rs/anyhow/1/anyhow/struct.Error.html
//! [`error-stack`]: https://docs.rs/error-stack/0.8
//! [`error_stack::Report`]: https://docs.rs/error-stack/0.8/error_stack/struct.Report.html
//! [`eyre`]: https://docs.rs/eyre/0.6
//! [`thiserror`]: https://docs.rs/thiserror
//! [`tracing`]: https://docs.rs/tracing
//! [`rootcause-backtrace`]: https://docs.rs/rootcause-backtrace
//! [`rootcause-tracing`]: https://docs.rs/rootcause-tracing
//! [`rootcause-preformat`]: https://docs.rs/rootcause-preformat

extern crate alloc;

#[macro_use]
mod macros;

pub mod handlers;
pub mod hooks;
pub mod markers;

pub mod compat;
pub mod option_ext;
pub mod prelude;
mod report;
pub mod report_attachment;
pub mod report_attachments;
pub mod report_collection;

mod into_report;
mod iterator_ext;
mod report_conversion;
mod result_ext;
mod util;
#[cfg(doctest)]
mod variance_tests;

pub use self::{
    into_report::{IntoReport, IntoReportCollection},
    report::{
        iter::{DowncastIterator, ReportIter},
        mut_::ReportMut,
        owned::Report,
        ref_::ReportRef,
    },
    report_conversion::ReportConversion,
};

/// A `Result` where the error is a [`Report`].
///
/// The context type defaults to [`Dynamic`](crate::markers::Dynamic).
///
/// # Examples
///
/// ```
/// use std::num::ParseIntError;
///
/// use rootcause::prelude::*;
///
/// fn parse_year(input: &str) -> rootcause::Result<i32, ParseIntError> {
///     input.parse().into_report()
/// }
///
/// let result: Result<i32, Report<ParseIntError>> = parse_year("MMXXVI");
/// assert!(result.is_err());
/// ```
pub type Result<T, C = markers::Dynamic> = core::result::Result<T, Report<C>>;

// Not public API. Referenced by macro-generated code and rootcause-backtrace.
#[doc(hidden)]
pub mod __private {
    // Used by rootcause-backtrace to find the directory containing rootcause. A
    // given version of rootcause-backtrace has to work with later semver-compatible
    // versions of rootcause, so this constant must keep its name, and it must stay
    // in `src/lib.rs`.
    pub const ROOTCAUSE_LOCATION: &core::panic::Location<'_> = core::panic::Location::caller();

    use alloc::fmt;
    #[doc(hidden)]
    pub use alloc::format;
    #[doc(hidden)]
    pub use core::{format_args, result::Result::Err};

    use crate::{
        Report, handlers,
        markers::{self, Dynamic},
        report_attachment::ReportAttachment,
    };

    #[doc(hidden)]
    #[inline]
    #[cold]
    #[must_use]
    #[track_caller]
    pub fn format_report(
        args: fmt::Arguments<'_>,
    ) -> Report<Dynamic, markers::Mutable, markers::SendSync> {
        if let Some(message) = args.as_str() {
            Report::new_sendsync_custom::<handlers::Display>(message).into_dynamic()
        } else {
            Report::new_sendsync_custom::<handlers::Display>(fmt::format(args)).into_dynamic()
        }
    }

    #[doc(hidden)]
    #[inline]
    #[cold]
    #[must_use]
    #[track_caller]
    pub fn format_report_attachment(
        args: fmt::Arguments<'_>,
    ) -> ReportAttachment<Dynamic, markers::SendSync> {
        if let Some(message) = args.as_str() {
            ReportAttachment::new_sendsync_custom::<handlers::Display>(message).into_dynamic()
        } else {
            ReportAttachment::new_sendsync_custom::<handlers::Display>(fmt::format(args))
                .into_dynamic()
        }
    }

    #[doc(hidden)]
    pub mod kind {
        use crate::{
            Report, handlers, markers, report_attachment::ReportAttachment,
            report_attachments::ReportAttachments, report_collection::ReportCollection,
        };

        #[doc(hidden)]
        pub struct Wrap<'a, T>(pub &'a T);

        #[doc(hidden)]
        pub trait SendSyncKind {
            #[inline(always)]
            fn thread_safety(&self) -> markers::SendSync {
                markers::SendSync
            }
        }

        impl<C> SendSyncKind for Wrap<'_, C> where C: markers::ObjectMarkerFor<markers::SendSync> {}

        #[doc(hidden)]
        pub trait LocalKind {
            #[inline(always)]
            fn thread_safety(&self) -> markers::Local {
                markers::Local
            }
        }

        impl<C> LocalKind for &Wrap<'_, C> where C: markers::ObjectMarkerFor<markers::Local> {}

        #[doc(hidden)]
        pub trait HandlerErrorKind {
            #[inline(always)]
            fn handler(&self) -> handlers::Error {
                handlers::Error
            }
        }

        impl<C> HandlerErrorKind for &&&Wrap<'_, C> where handlers::Error: handlers::ContextHandler<C> {}

        #[doc(hidden)]
        pub trait HandlerDisplayKind {
            #[inline(always)]
            fn handler(&self) -> handlers::Display {
                handlers::Display
            }
        }

        impl<C> HandlerDisplayKind for &&Wrap<'_, C> where handlers::Display: handlers::ContextHandler<C> {}

        #[doc(hidden)]
        pub trait HandlerDebugKind {
            #[inline(always)]
            fn handler(&self) -> handlers::Debug {
                handlers::Debug
            }
        }

        impl<C> HandlerDebugKind for &Wrap<'_, C> where handlers::Debug: handlers::ContextHandler<C> {}

        #[doc(hidden)]
        pub trait HandlerAnyKind {
            #[inline(always)]
            fn handler(&self) -> handlers::Any {
                handlers::Any
            }
        }

        impl<C> HandlerAnyKind for Wrap<'_, C> where handlers::Any: handlers::ContextHandler<C> {}

        #[doc(hidden)]
        #[must_use]
        #[track_caller]
        pub fn macro_helper_new_report<H, T, C>(
            _handler: H,
            _thread_safety: T,
            context: C,
        ) -> Report<C, markers::Mutable, T>
        where
            H: handlers::ContextHandler<C>,
            C: markers::ObjectMarkerFor<T>,
        {
            Report::from_parts::<H>(context, ReportCollection::new(), ReportAttachments::new())
        }

        #[doc(hidden)]
        #[must_use]
        #[track_caller]
        pub fn macro_helper_new_report_attachment<H, T, A>(
            _handler: H,
            _thread_safety: T,
            attachment: A,
        ) -> ReportAttachment<A, T>
        where
            H: handlers::AttachmentHandler<A>,
            A: markers::ObjectMarkerFor<T>,
        {
            ReportAttachment::new_custom::<H>(attachment)
        }
    }
}
