//! Conversions to and from the errors of other libraries.
//!
//! You can adopt rootcause one function at a time. Functions that use rootcause
//! can call functions that use another library, and the other way around.
//!
//! To convert one function, change its return type to `Result<T, Report>`, and
//! call [`into_rootcause`] on the results of functions that still use the other
//! library. If both kinds of functions are in the same module, see [Using two
//! libraries in one module](#using-two-libraries-in-one-module) for the
//! imports. The [`anyhow_migration.rs`] example shows a small program at five
//! stages of the conversion.
//!
//! | Module            | Converts to and from             | Feature                |
//! | ----------------- | -------------------------------- | ---------------------- |
//! | [`anyhow1`]       | [`anyhow::Error`]                | `compat-anyhow1`       |
//! | [`boxed_error`]   | `Box<dyn Error>`                 | none                   |
//! | [`error_stack08`] | [`error_stack::Report`]          | `compat-error-stack08` |
//! | [`eyre06`]        | [`eyre::Report`]                 | `compat-eyre06`        |
//!
//! This module also has [`MainReport`], for returning a report from `main`.
//!
//! # Converting errors
//!
//! Use [`into_rootcause`] to convert an error, or a `Result` that contains one,
//! to rootcause. In the other direction, the `?` operator converts a [`Report`]
//! to an [`anyhow::Error`], an [`eyre::Report`] or a `Box<dyn Error>`:
//!
//! ```
//! # #[cfg(feature = "compat-anyhow1")] {
//! use rootcause::prelude::*;
//!
//! fn old_parser(input: &str) -> anyhow::Result<u32> {
//!     Ok(input.parse()?)
//! }
//!
//! // Calls a function that uses anyhow
//! fn new_loader(input: &str) -> Result<u32, Report> {
//!     let value: u32 = old_parser(input)
//!         .into_rootcause()
//!         .context("Invalid setting")?;
//!     Ok(value)
//! }
//!
//! // Calls a function that uses rootcause
//! fn old_main(input: &str) -> anyhow::Result<u32> {
//!     let value: u32 = new_loader(input)?;
//!     Ok(value)
//! }
//!
//! let output: String = old_main("seven").unwrap_err().to_string();
//! assert!(output.contains("● Invalid setting"));
//! assert!(output.contains("● invalid digit found in string"));
//! # }
//! ```
//!
//! The methods of the other library, such as anyhow's `context`, are not
//! available on a `Result<T, Report>`, because [`Report`] does not implement
//! [`Error`](core::error::Error). Convert the `Result` first, with a method
//! such as [`into_anyhow`](anyhow1::IntoAnyhow::into_anyhow).
//!
//! The conversions from rootcause have some limits:
//!
//! - A [`Local`] report can only be converted to a
//!   `Box<dyn Error>`.
//! - For error-stack, `?` only works for one return type. See
//!   [`error_stack08`].
//!
//! # What a conversion keeps
//!
//! The converted error contains the original one as a single value. This
//! affects code that searches for a specific error, or that prints a short
//! message:
//!
//! - After a conversion to rootcause, the report has one context, which is the
//!   whole original error. To find an [`io::Error`](std::io::Error) that was
//!   converted from anyhow, search for an [`anyhow::Error`], and then use its
//!   `downcast_ref` method.
//! - After a conversion from rootcause, the other library sees one error
//!   without a source. To get the report back with all of its contexts and
//!   attachments, downcast the error to [`ReportAsError`].
//! - If you format an error that was converted from rootcause with `{}`, you
//!   get the whole report, on several lines. An [`anyhow::Error`] normally only
//!   prints its outermost message.
//!
//! # Reports inside other error types
//!
//! A [`Report`] can be a field of an error type that uses `thiserror` 2, with
//! `#[from]`, `#[source]` or `#[error(transparent)]`:
//!
//! ```
//! use rootcause::prelude::*;
//!
//! #[derive(Debug, thiserror::Error)]
//! enum AppError {
//!     #[error("Failed to load the settings")]
//!     Settings(#[from] Report),
//! }
//!
//! fn load() -> Result<(), Report> {
//!     Err(report!("Connection refused"))?
//! }
//!
//! fn start() -> Result<(), AppError> {
//!     load()?;
//!     Ok(())
//! }
//! # use std::error::Error;
//! # let error = start().unwrap_err();
//! # assert_eq!(error.to_string(), "Failed to load the settings");
//! # assert!(error.source().unwrap().to_string().contains("● Connection refused"));
//! ```
//!
//! This is useful while you migrate a large codebase. In new code, use a
//! `Report<AppError>` instead, which keeps the contexts and attachments
//! accessible at every level.
//!
//! The source is formatted as the whole report. Do not also include the field in
//! the message, or the report can be shown twice.
//!
//! With other derive macros, such as `derive_more` or `snafu`, use a
//! `Box<dyn Error + Send + Sync>` as the field, and convert the report with
//! `.into()`.
//!
//! # Using two libraries in one module
//!
//! If both `rootcause::prelude::*` and [`anyhow::Context`] or [`eyre::WrapErr`]
//! are in scope, most calls to `.context()` are ambiguous and do not compile.
//! With `error_stack::ResultExt`, calls to `.attach()` are ambiguous, or the
//! methods of rootcause are not found.
//!
//! An import inside a function does not hide the imports of the module. Do not
//! import any of these traits at the top of the module. Instead, import the one
//! that you need inside each function:
//!
//! ```
//! # #[cfg(feature = "compat-anyhow1")] {
//! use std::fs;
//!
//! use rootcause::Report;
//!
//! fn old_read(path: &str) -> anyhow::Result<String> {
//!     use anyhow::Context;
//!
//!     fs::read_to_string(path).context("Failed to read the settings")
//! }
//!
//! fn new_start(path: &str) -> Result<String, Report> {
//!     use rootcause::prelude::*;
//!
//!     let settings: String = old_read(path)
//!         .into_rootcause()
//!         .context("Failed to start")?;
//!     Ok(settings)
//! }
//! # assert!(new_start("/missing").unwrap_err().to_string().contains("● Failed to start"));
//! # }
//! ```
//!
//! [`anyhow_migration.rs`]: https://github.com/rootcause-rs/rootcause/blob/main/examples/anyhow_migration.rs
//! [`eyre::WrapErr`]: ::eyre::WrapErr
//! [`anyhow::Error`]: ::anyhow::Error
//! [`anyhow::Context`]: ::anyhow::Context
//! [`error_stack::Report`]: ::error_stack08::Report
//! [`into_rootcause`]: IntoRootcause::into_rootcause

use crate::{
    IntoReport, Report, ReportRef,
    markers::{self, Cloneable, Dynamic, Local},
};

/// Converts the errors of other libraries to a [`Report`].
///
/// It is implemented for the error types that are listed in the [module
/// documentation](self), and for each `Result` that contains one of them.
/// Errors that implement `Error + Send + Sync` do not need it, because the `?`
/// operator converts them.
///
/// # Examples
///
/// Collecting the errors of several calls:
///
/// ```
/// use std::error::Error;
///
/// use rootcause::{prelude::*, report_collection::ReportCollection};
///
/// fn send(address: &str) -> Result<(), Box<dyn Error + Send + Sync>> {
///     Err(format!("Mailbox is full: {address}"))?
/// }
///
/// let mut failures = ReportCollection::new();
/// for address in ["ann@example.com", "bo@example.com"] {
///     if let Err(error) = send(address) {
///         let report: Report = error.into_rootcause();
///         failures.push(report.into_cloneable());
///     }
/// }
/// assert_eq!(failures.len(), 2);
/// ```
pub trait IntoRootcause {
    /// The converted type, which is a [`Report`], or a `Result` that contains
    /// one.
    type Output;

    /// Converts an error to a report, or the error of a `Result`.
    ///
    /// This runs the [report creation hooks](crate::hooks::report_creation),
    /// which by default add the location of the caller.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn into_rootcause(self) -> Self::Output;
}

impl<T, E: IntoRootcause> IntoRootcause for Result<T, E> {
    type Output = Result<T, E::Output>;

    #[inline]
    fn into_rootcause(self) -> Self::Output {
        // map_err doesn't work well with #[track_caller]
        match self {
            Self::Ok(t) => Ok(t),
            Self::Err(e) => Err(e.into_rootcause()),
        }
    }
}

pub mod boxed_error;

#[cfg(feature = "compat-anyhow1")]
#[cfg_attr(docsrs, doc(cfg(feature = "compat-anyhow1")))]
pub mod anyhow1;

#[cfg(feature = "compat-error-stack08")]
#[cfg_attr(docsrs, doc(cfg(feature = "compat-error-stack08")))]
pub mod error_stack08;

#[cfg(feature = "compat-eyre06")]
#[cfg_attr(docsrs, doc(cfg(feature = "compat-eyre06")))]
pub mod eyre06;

/// A [`Report`] that implements [`Error`](core::error::Error).
///
/// This is the type that other libraries see after a conversion from rootcause.
/// Downcast an error to this type to get the report back. The type parameters
/// have to match. The default is right for a [`Report`] that was converted to
/// anyhow, eyre or a boxed error. Use `ReportAsError<Dynamic, Local>` for a
/// [`Local`] report, and `ReportAsError<C>` for a `Report<C>` that was converted
/// to error-stack.
///
/// You can also create one with `ReportAsError::from(report)`, to pass a report
/// to a function that requires an [`Error`](core::error::Error).
///
/// The [`source`](core::error::Error::source) is always `None`, because the
/// formatted output already contains the whole report.
///
/// # Examples
///
/// ```
/// use std::error::Error;
///
/// use rootcause::{compat::ReportAsError, prelude::*};
///
/// fn check(quota: u32) -> Result<(), Box<dyn Error + Send + Sync>> {
///     Err(report!("Quota exceeded").attach(quota))?
/// }
///
/// let error: Box<dyn Error + Send + Sync> = check(100).unwrap_err();
/// let ReportAsError(report) = error.downcast_ref::<ReportAsError>().unwrap();
/// let quota: Option<&u32> = report
///     .attachments()
///     .iter()
///     .find_map(|attachment| attachment.downcast_inner());
/// assert_eq!(quota, Some(&100));
/// ```
pub struct ReportAsError<C: ?Sized + 'static = Dynamic, T: 'static = markers::SendSync>(
    pub Report<C, markers::Cloneable, T>,
);

impl<C: ?Sized, T> Clone for ReportAsError<C, T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<C: ?Sized, T> core::fmt::Debug for ReportAsError<C, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(&self.0, f)
    }
}

impl<C: ?Sized, T> core::fmt::Display for ReportAsError<C, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(&self.0, f)
    }
}

impl<C: ?Sized, T> core::error::Error for ReportAsError<C, T> {}

impl<C: ?Sized, O, T> From<Report<C, O, T>> for ReportAsError<C, T> {
    fn from(value: Report<C, O, T>) -> Self {
        ReportAsError(value.into_cloneable())
    }
}

impl<C: ?Sized, T> From<ReportRef<'_, C, markers::Cloneable, T>> for ReportAsError<C, T> {
    fn from(value: ReportRef<'_, C, markers::Cloneable, T>) -> Self {
        ReportAsError(value.clone_arc())
    }
}

/// The error type for a `main` function that returns a report.
///
/// If `main` returns an error, Rust prints it with `{:?}`. For a plain
/// [`Report`], this also formats the contexts and attachments with `{:?}`,
/// which for example adds quotes around strings. A [`MainReport`] is always
/// formatted with `{}`.
///
/// The `?` operator converts reports, and errors that implement
/// [`Error`](core::error::Error), to a [`MainReport`]. For a `Box<dyn Error>`,
/// and for the errors of other libraries, call [`into_rootcause`] first.
///
/// The attachments of a report from error-stack are not printed. See
/// [`error_stack08`] for how to include them.
///
/// [`into_rootcause`]: IntoRootcause::into_rootcause
///
/// # Examples
///
/// ```should_panic
/// use rootcause::{compat::MainReport, prelude::*};
///
/// fn main() -> Result<(), MainReport> {
///     Err(report!("Port is in use").attach("port: 80"))?
/// }
/// ```
///
/// This prints:
///
/// ```text
/// Error:
///  ● Port is in use
///  ├ src/main.rs:4
///  ╰ port: 80
/// ```
///
/// With `Result<(), Report>`, it would print:
///
/// ```text
/// Error:
///  ● "Port is in use"
///  ├ src/main.rs:4
///  ╰ "port: 80"
/// ```
#[derive(Clone)]
#[repr(transparent)]
pub struct MainReport(Report<Dynamic, Cloneable, Local>);

impl<E: IntoReport<Local>> From<E> for MainReport {
    #[track_caller]
    fn from(value: E) -> Self {
        Self(value.into_report().into_dynamic().into_cloneable())
    }
}

impl From<MainReport> for Report<Dynamic, Cloneable, Local> {
    fn from(value: MainReport) -> Self {
        value.0
    }
}

impl core::fmt::Debug for MainReport {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(&self.0, f)
    }
}
