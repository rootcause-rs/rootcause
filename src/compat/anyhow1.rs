//! Conversions to and from [`anyhow`] 1.x.
//!
//! This requires the `compat-anyhow1` feature. See the
//! [`compat`](crate::compat) module for how to convert errors, and for what a
//! conversion keeps.
//!
//! # Examples
//!
//! Finding an error that was converted from anyhow:
//!
//! ```
//! use std::io;
//!
//! use rootcause::prelude::*;
//!
//! fn is_file_missing(report: &Report) -> bool {
//!     report
//!         .iter_downcast_context::<anyhow::Error>()
//!         .filter_map(|error| error.downcast_ref::<io::Error>())
//!         .any(|error| error.kind() == io::ErrorKind::NotFound)
//! }
//!
//! let error = anyhow::Error::new(io::Error::from(io::ErrorKind::NotFound));
//! let report: Report = error.context("No settings").into_rootcause();
//! assert!(is_file_missing(&report));
//! ```
//!
//! Using anyhow's `context` method on a `Result<T, Report>`:
//!
//! ```
//! use anyhow::Context;
//! use rootcause::{Report, compat::anyhow1::IntoAnyhow, report};
//!
//! fn connect() -> Result<(), Report> {
//!     Err(report!("The server is offline"))
//! }
//!
//! fn synchronize() -> anyhow::Result<()> {
//!     connect().into_anyhow().context("Failed to synchronize")
//! }
//!
//! let error: anyhow::Error = synchronize().unwrap_err();
//! assert_eq!(error.to_string(), "Failed to synchronize");
//! assert!(format!("{error:?}").contains("● The server is offline"));
//! ```

use rootcause_internals::handlers::{ContextFormattingStyle, ContextHandler, FormattingFunction};

use super::IntoRootcause;
use crate::{Report, compat::ReportAsError, markers};

/// The handler that [`into_rootcause`] uses for an [`anyhow::Error`].
///
/// It uses the formatting of the original error, and shows its sources.
///
/// [`into_rootcause`]: crate::compat::IntoRootcause::into_rootcause
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Copy, Clone, Debug)]
pub struct AnyhowHandler;

impl ContextHandler<anyhow::Error> for AnyhowHandler {
    fn source(anyhow_error: &anyhow::Error) -> Option<&(dyn core::error::Error + 'static)> {
        anyhow_error.source()
    }

    fn display(
        anyhow_error: &anyhow::Error,
        formatter: &mut core::fmt::Formatter<'_>,
    ) -> core::fmt::Result {
        core::fmt::Display::fmt(anyhow_error, formatter)
    }

    fn debug(
        anyhow_error: &anyhow::Error,
        formatter: &mut core::fmt::Formatter<'_>,
    ) -> core::fmt::Result {
        core::fmt::Debug::fmt(anyhow_error, formatter)
    }

    fn preferred_formatting_style(
        _value: &anyhow::Error,
        formatting_function: FormattingFunction,
    ) -> ContextFormattingStyle {
        ContextFormattingStyle::new(formatting_function)
            // The `Debug` output already contains the sources
            .with_follow_source(formatting_function == FormattingFunction::Display)
    }
}

impl IntoRootcause for anyhow::Error {
    type Output = Report;

    #[inline(always)]
    fn into_rootcause(self) -> Self::Output {
        Report::new_sendsync_custom::<AnyhowHandler>(self).into_dynamic()
    }
}

/// Converts a [`Report`], or a `Result` that contains one, to anyhow.
///
/// This is only implemented for [`SendSync`](markers::SendSync) reports.
/// [`From`] is also implemented, so you can use `?` or `.into()` instead. This
/// method is useful to call a method of anyhow on the result. See the [module
/// documentation](self) for an example.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
pub trait IntoAnyhow {
    /// The converted type, which is an [`anyhow::Error`], or a `Result` that
    /// contains one.
    type Output;

    /// Converts a report to an [`anyhow::Error`], or the error of a `Result`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    fn into_anyhow(self) -> Self::Output;
}

impl<C: ?Sized, O> IntoAnyhow for Report<C, O> {
    type Output = anyhow::Error;

    fn into_anyhow(self) -> Self::Output {
        anyhow::Error::from(self)
    }
}

impl<T, C: ?Sized, O> IntoAnyhow for Result<T, Report<C, O>> {
    type Output = Result<T, anyhow::Error>;

    fn into_anyhow(self) -> Self::Output {
        self.map_err(|r| r.into_anyhow())
    }
}

impl<C: ?Sized, O> From<Report<C, O, markers::SendSync>> for anyhow::Error {
    fn from(report: Report<C, O, markers::SendSync>) -> Self {
        anyhow::Error::new(ReportAsError(report.into_dynamic().into_cloneable()))
    }
}
