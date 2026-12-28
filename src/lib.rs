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

//! An error reporting library with structured, inspectable error reports.
//!
//! <img src="https://github.com/rootcause-rs/rootcause/raw/main/rootcause.png" width="192">
//!
//! rootcause provides the [`Report`] type, which you use as the error type of your
//! functions: `Result<T, Report>`. The `?` operator converts most other errors to
//! reports. As a report is returned through your code, you can add to it:
//!
//! - Context, which describes what went wrong at a higher level, such as "Failed to
//!   read the user list".
//! - Attachments, which are details such as a file path or a request ID.
//!
//! Both can be values of your own types, not only strings. You can print the report
//! as a readable message, or handle the error in code, where the values still have
//! their original types.
//!
//! For example, the error "No such file or directory" does not say which file is
//! missing, or what the program needed it for. `count_users` adds both, and its
//! caller adds another context:
//!
//! ```
//! use std::fs;
//!
//! use rootcause::prelude::*;
//!
//! fn count_users(path: &str) -> Result<usize, Report> {
//!     let users: String = fs::read_to_string(path)
//!         .attach_with(|| format!("path: {path}"))
//!         .context("Failed to read the user list")?;
//!     Ok(users.lines().count())
//! }
//!
//! fn print_statistics() -> Result<(), Report> {
//!     let count: usize = count_users("users.txt").context("Failed to create the statistics")?;
//!     println!("{count} users");
//!     Ok(())
//! }
//!
//! fn main() {
//!     if let Err(report) = print_statistics() {
//!         eprintln!("{report}");
//! #         let output = report.to_string();
//! #         assert!(output.starts_with("\n ● Failed to create the statistics\n"));
//! #         assert!(output.contains(" ● Failed to read the user list\n"));
//! #         assert!(output.contains(" ╰ path: users.txt\n"));
//!     }
//! }
//! ```
//!
//! This prints:
//!
//! ```text
//!  ● Failed to create the statistics
//!  ├ src/main.rs:13
//!  │
//!  ● Failed to read the user list
//!  ├ src/main.rs:8
//!  │
//!  ● No such file or directory (os error 2)
//!  ├ src/main.rs:7
//!  ╰ path: users.txt
//! ```
//!
//! The original error is at the bottom. Each call to [`context`] added a step above
//! it, and [`attach_with`] added the path. [`attach_with`] only runs its closure if
//! there is an error. Use [`attach`] if you already have the value. By default, a
//! report also contains the source location where each step was created.
//!
//! For a longer introduction, see the [`basic.rs`] example.
//!
//! # Structure of a report
//!
//! A report describes the history of a failure. It starts with the original error,
//! and each call to [`context`] adds a step above it. Each step has:
//!
//! - A context, which describes what went wrong. In the example, the contexts are
//!   the two messages and the original I/O error.
//! - Attachments, which are additional details. In the example, these are the path
//!   and the source locations.
//! - Children, which are the reports of the steps that led to this one.
//!
//! Most reports are a simple chain, where each step has at most one child. A step
//! can also have several children, for example if every attempt to download a file
//! failed (see [`retry_with_collection.rs`]). A report is therefore a tree, and the
//! step at the top is called the root.
//!
//! # Handling errors
//!
//! Contexts and attachments are stored with their original types. This means that
//! you can search the contexts for a specific type of error, and use its methods and
//! fields:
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
//! The search does not include the [`source`](core::error::Error::source) of an
//! error.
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
//!     #[error("The user database is unavailable")]
//!     DatabaseUnavailable,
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
//!     LoginError::DatabaseUnavailable => println!("Try again later"),
//! }
//! # assert!(matches!(report.current_context(), LoginError::WrongPassword));
//! ```
//!
//! In a function that returns `Report<LoginError>`, `?` only accepts a `LoginError`
//! or a `Report<LoginError>`. Use [`context`] to add a `LoginError` on top of another
//! error, such as `.context(LoginError::DatabaseUnavailable)?` after a failed query.
//!
//! See [`inspecting_errors.rs`] and [`typed_reports.rs`] for longer examples.
//!
//! # Design goals
//!
//! - **Ergonomic**: The `?` operator should work with most error types, even ones
//!   not designed for this library.
//! - **Multi-failure tracking**: When several operations fail, such as retry attempts
//!   or the items of a batch, one report should be able to contain all of the
//!   failures.
//! - **Inspectable**: The objects in a report should not be glorified strings. It
//!   should be easy to inspect them and interact with them.
//! - **Optionally typed**: You should be able to choose whether the type of the error
//!   is part of the function signature.
//! - **Beautiful**: The default output should look pleasant.
//! - **Customizable**: If the default does not match your needs, you should be able to
//!   change which information is collected and how it is formatted.
//! - **Self-documenting**: Reports should automatically capture information that is
//!   useful for debugging, such as source locations.
//! - **Cloneable**: It should be possible to clone a report when you need to.
//! - **Lightweight**: A [`Report`] should have the size of a pointer, to keep
//!   `Result<T, Report>` small and fast.
//!
//! # Where to find things
//!
//! - Creating reports from messages and other values: [`report!`] and [`bail!`].
//! - Adding information to a `Result`: [`ResultExt`]. For an `Option`, import
//!   [`OptionExt`], which is not in the prelude.
//! - Returning all errors instead of only the first: [`IteratorExt`] and
//!   [`ReportCollection`].
//! - Inspecting and modifying reports: [`Report`].
//! - Converting between types of reports, for example to clone one: [conversions of
//!   `Report`](Report#conversions).
//! - Returning a report from `main`: [`MainReport`], which prints it as in the
//!   first example. A plain [`Report`] is printed with `{:?}`, which for example
//!   adds quotes around strings.
//! - Changing how one value is formatted: [`handlers`].
//! - Changing how all reports are formatted, or adding an attachment to all of
//!   them: [`hooks`].
//! - Adding backtraces or [`tracing`] spans: the [companion
//!   crates](#companion-crates).
//! - Converting to and from `Box<dyn Error>` and the errors of other libraries:
//!   [`compat`].
//!
//! The [examples directory] has complete programs for many of these.
//!
//! # Report type parameters
//!
//! [`Report`] has three type parameters. The defaults work for most code, so you can
//! come back to this when you need something else. Each parameter is a choice
//! between features that exclude each other:
//!
//! - The context at the root: [`Dynamic`] (the default) accepts errors of any type.
//!   Use a specific type, as in `Report<LoginError>`, if callers need to handle the
//!   error.
//! - The ownership: [`Mutable`] (the default) reports can be modified. Use
//!   [`Cloneable`] if you need the same report in several places.
//! - The thread safety: [`SendSync`] (the default) reports can be sent to other
//!   threads. Use [`Local`] if the report has to contain values that are not
//!   `Send + Sync`, such as an `Rc`.
//!
//! See [`markers`] for more details.
//!
//! # Features
//!
//! The crate is `no_std`, but requires `alloc`. These features enable conversions
//! to and from other libraries:
//!
//! - `compat-anyhow1`: [`anyhow`] 1.x
//! - `compat-error-stack08`: [`error-stack`] 0.8.x
//! - `compat-eyre06`: [`eyre`] 0.6.x, which requires `std`
//!
//! # Companion crates
//!
//! These features are in separate crates, to keep the core library lightweight:
//!
//! - [`rootcause-backtrace`] has a hook that adds a backtrace to each report.
//! - [`rootcause-tracing`] has a hook that adds the current [`tracing`] spans to each
//!   report. It also has a layer that is needed to record the fields of the spans.
//! - [`rootcause-preformat`] creates a copy of a report, where all contexts and
//!   attachments are formatted as strings. The copy can be modified and sent to
//!   other threads, even if the original could not.
//!
//! # Acknowledgements
//!
//! This library is inspired by [`anyhow`], [`thiserror`] and [`error-stack`].
//!
//! [`Dynamic`]: crate::markers::Dynamic
//! [`Mutable`]: crate::markers::Mutable
//! [`Cloneable`]: crate::markers::Cloneable
//! [`SendSync`]: crate::markers::SendSync
//! [`Local`]: crate::markers::Local
//! [`context`]: crate::prelude::ResultExt::context
//! [`attach`]: crate::prelude::ResultExt::attach
//! [`attach_with`]: crate::prelude::ResultExt::attach_with
//! [`ResultExt`]: crate::prelude::ResultExt
//! [`IteratorExt`]: crate::prelude::IteratorExt
//! [`OptionExt`]: crate::option_ext::OptionExt
//! [`ReportCollection`]: crate::report_collection::ReportCollection
//! [`MainReport`]: crate::compat::MainReport
//! [`retry_with_collection.rs`]: https://github.com/rootcause-rs/rootcause/blob/main/examples/retry_with_collection.rs
//! [`inspecting_errors.rs`]: https://github.com/rootcause-rs/rootcause/blob/main/examples/inspecting_errors.rs
//! [`typed_reports.rs`]: https://github.com/rootcause-rs/rootcause/blob/main/examples/typed_reports.rs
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

/// Compiles and runs the examples in the README.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
