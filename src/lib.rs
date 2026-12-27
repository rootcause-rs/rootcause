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

//! Structured error reports that show what failed, why, and where.
//!
//! <img src="https://github.com/rootcause-rs/rootcause/raw/main/rootcause.png" width="192">
//!
//! An error such as "No such file or directory" does not say which file is missing,
//! or what the program needed it for. With rootcause, you add this information as
//! the error is returned through your code. The result is a [`Report`], which you
//! can print, or inspect in code that handles the error.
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
//! The error at the bottom caused the one above it. [`context`] added the error at
//! the top, and [`attach`] added the path. The source locations are added
//! automatically, and show where each part of the report was created. Both methods
//! are optional: `?` is enough to convert an error to a report.
//!
//! # Structure of a report
//!
//! A report is a tree, and each node describes one error. A node has:
//!
//! - A context, which describes what went wrong. In the example, the contexts are
//!   the message "Failed to read the user list" and the original I/O error.
//! - Attachments, which are additional details. In the example, these are the path
//!   and the source locations.
//! - Children, which are the errors that caused this one. There can be more than
//!   one, for example if every attempt to download a file failed.
//!
//! # Handling errors
//!
//! Contexts and attachments keep their original types. This means that you can
//! search the contexts for a specific type of error, and use its methods and fields:
//!
//! ```
//! use std::io;
//!
//! use rootcause::prelude::*;
//!
//! fn is_file_missing(report: &Report) -> bool {
//!     report
//!         .iter_downcast_context::<io::Error>()
//!         .any(|error| error.kind() == io::ErrorKind::NotFound)
//! }
//! # let error = io::Error::from(io::ErrorKind::NotFound);
//! # let report: Report = report!(error).context("Failed to read the user list").into_dynamic();
//! # assert!(is_file_missing(&report));
//! ```
//!
//! Return a plain [`Report`] if callers only need to print the error or pass it on.
//! If you expect them to handle it, make its type a part of the function signature.
//! They can then access it without searching:
//!
//! ```
//! use rootcause::prelude::*;
//!
//! // Implements `Error` with the `thiserror` crate
//! #[derive(Debug, thiserror::Error)]
//! enum LoginError {
//!     #[error("Wrong password")]
//!     WrongPassword,
//!     #[error("The account is locked")]
//!     Locked,
//! }
//!
//! fn log_in(password: &str) -> Result<(), Report<LoginError>> {
//! #     if password == "hunter2" {
//! #         return Ok(());
//! #     }
//!     // ...
//!     Err(report!(LoginError::WrongPassword))
//! }
//!
//! let report: Report<LoginError> = log_in("123456").unwrap_err();
//! match report.current_context() {
//!     LoginError::WrongPassword => println!("Try again"),
//!     LoginError::Locked => println!("Contact support"),
//! }
//! # assert!(matches!(report.current_context(), LoginError::WrongPassword));
//! ```
//!
//! # Where to find things
//!
//! - Creating reports from messages and other values: [`report!`] and [`bail!`].
//! - Adding information to a `Result`: [`ResultExt`]. For an `Option`, import
//!   [`OptionExt`], which is not in the prelude.
//! - Returning all errors instead of only the first: [`IteratorExt`] and
//!   [`ReportCollection`].
//! - Inspecting and modifying reports: [`Report`].
//! - Returning a report from `main`: [`MainReport`], which prints it as in the
//!   first example.
//! - Changing how one value is formatted: [`handlers`].
//! - Changing how all reports are formatted, or adding an attachment to all of
//!   them: [`hooks`].
//! - Converting to and from the errors of other libraries: [`compat`].
//!
//! The [examples directory] has complete programs. Start with [`basic.rs`].
//!
//! # Report type parameters
//!
//! [`Report`] has three type parameters, and the defaults work for most code:
//!
//! - The type of the context at the top of the tree (the root), as in
//!   `Report<LoginError>`. By default, the type is not known at compile time.
//! - Whether the report can be modified or cloned.
//! - Whether the report can be sent to other threads.
//!
//! See [`markers`] for all of the options.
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
//! - [`rootcause-tracing`] has a hook and a [`tracing`] layer, which add the current
//!   spans to each report.
//! - [`rootcause-preformat`] converts any report to one that can be modified and
//!   sent to other threads, by formatting its contexts and attachments as strings.
//!
//! # Acknowledgements
//!
//! This library is inspired by [`anyhow`], [`thiserror`] and [`error-stack`].
//!
//! [`context`]: crate::prelude::ResultExt::context
//! [`attach`]: crate::prelude::ResultExt::attach
//! [`ResultExt`]: crate::prelude::ResultExt
//! [`IteratorExt`]: crate::prelude::IteratorExt
//! [`OptionExt`]: crate::option_ext::OptionExt
//! [`ReportCollection`]: crate::report_collection::ReportCollection
//! [`MainReport`]: crate::compat::MainReport
//! [examples directory]: https://github.com/rootcause-rs/rootcause/tree/main/examples
//! [`basic.rs`]: https://github.com/rootcause-rs/rootcause/blob/main/examples/basic.rs
//! [`anyhow`]: https://docs.rs/anyhow
//! [`error-stack`]: https://docs.rs/error-stack
//! [`eyre`]: https://docs.rs/eyre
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
