//! Conversions to and from [`eyre`] 0.6.x.
//!
//! This requires the `compat-eyre06` feature, which needs `std`. See the
//! [`compat`](crate::compat) module for how to convert errors, and for what a
//! conversion keeps.
//!
//! # Examples
//!
//! Using eyre's `wrap_err` method on a `Result<T, Report>`:
//!
//! ```
//! use eyre::WrapErr;
//! use rootcause::{Report, compat::eyre06::IntoEyre, report};
//!
//! fn render() -> Result<(), Report> {
//!     Err(report!("Unknown font"))
//! }
//!
//! fn export() -> eyre::Result<()> {
//!     render().into_eyre().wrap_err("Failed to export the document")
//! }
//!
//! let error: eyre::Report = export().unwrap_err();
//! assert_eq!(error.to_string(), "Failed to export the document");
//! assert!(error.root_cause().to_string().contains("● Unknown font"));
//! ```

use rootcause_internals::handlers::{ContextFormattingStyle, ContextHandler, FormattingFunction};

use super::IntoRootcause;
use crate::{Report, compat::ReportAsError, markers};

/// The handler that [`into_rootcause`] uses for an [`eyre::Report`].
///
/// It uses the formatting of the original error, and shows its sources.
///
/// [`into_rootcause`]: crate::compat::IntoRootcause::into_rootcause
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Copy, Clone, Debug)]
pub struct EyreHandler;

impl ContextHandler<eyre::Report> for EyreHandler {
    fn source(eyre_error: &eyre::Report) -> Option<&(dyn core::error::Error + 'static)> {
        eyre_error.source()
    }

    fn display(
        eyre_error: &eyre::Report,
        formatter: &mut core::fmt::Formatter<'_>,
    ) -> core::fmt::Result {
        core::fmt::Display::fmt(eyre_error, formatter)
    }

    fn debug(
        eyre_error: &eyre::Report,
        formatter: &mut core::fmt::Formatter<'_>,
    ) -> core::fmt::Result {
        core::fmt::Debug::fmt(eyre_error, formatter)
    }

    fn preferred_formatting_style(
        _value: &eyre::Report,
        formatting_function: FormattingFunction,
    ) -> ContextFormattingStyle {
        ContextFormattingStyle::new(formatting_function)
            // The `Debug` output already contains the sources
            .with_follow_source(formatting_function == FormattingFunction::Display)
    }
}

impl IntoRootcause for eyre::Report {
    type Output = Report;

    #[inline(always)]
    fn into_rootcause(self) -> Self::Output {
        Report::new_sendsync_custom::<EyreHandler>(self).into_dynamic()
    }
}

/// Converts a [`Report`], or a `Result` that contains one, to eyre.
///
/// This is only implemented for [`SendSync`](markers::SendSync) reports.
/// [`From`] is also implemented, so you can use `?` or `.into()` instead. This
/// method is useful to call a method of eyre on the result. See the [module
/// documentation](self) for an example.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
pub trait IntoEyre {
    /// The converted type, which is an [`eyre::Report`], or a `Result` that
    /// contains one.
    type Output;

    /// Converts a report to an [`eyre::Report`], or the error of a `Result`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn into_eyre(self) -> Self::Output;
}

impl<C: ?Sized, O> IntoEyre for Report<C, O> {
    type Output = eyre::Report;

    fn into_eyre(self) -> Self::Output {
        eyre::Report::from(self)
    }
}

impl<T, C: ?Sized, O> IntoEyre for Result<T, Report<C, O>> {
    type Output = Result<T, eyre::Report>;

    fn into_eyre(self) -> Self::Output {
        // `#[track_caller]` does not apply to closures, so this cannot use `map_err`
        match self {
            Ok(value) => Ok(value),
            Err(report) => Err(report.into_eyre()),
        }
    }
}

impl<C: ?Sized, O> From<Report<C, O, markers::SendSync>> for eyre::Report {
    #[track_caller]
    fn from(report: Report<C, O, markers::SendSync>) -> Self {
        eyre::Report::new(ReportAsError(report.into_dynamic().into_cloneable()))
    }
}
