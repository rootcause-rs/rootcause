//! Conversions to and from `Box<dyn Error>`.
//!
//! See the [`compat`](crate::compat) module for how to convert errors, and for
//! what a conversion keeps.
//!
//! The boxed type depends on the thread safety of the report:
//!
//! | Report                             | Boxed error                      |
//! | ---------------------------------- | -------------------------------- |
//! | [`SendSync`] (the default)         | `Box<dyn Error + Send + Sync>`   |
//! | [`Local`]                          | `Box<dyn Error>`                 |
//!
//! To return a [`SendSync`] report from a function that uses `Box<dyn Error>`,
//! use [`Report::into_local`] first.
//!
//! In the other direction, a `Box<dyn Error>` is converted to a [`Local`]
//! report. The `?` operator cannot convert that to the default [`Report`].
//! Change the old function to return `Box<dyn Error + Send + Sync>`, or let the
//! new one return a `Report<Dynamic, Mutable, Local>`. In that case, use
//! [`local_context`](crate::prelude::ResultExt::local_context) instead of
//! `context`.
//!
//! # Examples
//!
//! ```
//! use std::error::Error;
//!
//! use rootcause::{Report, report};
//!
//! fn validate() -> Result<(), Report> {
//!     Err(report!("The title is empty"))
//! }
//!
//! fn publish() -> Result<(), Box<dyn Error + Send + Sync>> {
//!     validate()?;
//!     Ok(())
//! }
//!
//! fn publish_plain() -> Result<(), Box<dyn Error>> {
//!     validate().map_err(Report::into_local)?;
//!     Ok(())
//! }
//!
//! assert!(publish().unwrap_err().to_string().contains("● The title is empty"));
//! assert!(publish_plain().unwrap_err().to_string().contains("● The title is empty"));
//! ```
//!
//! Storing the error instead of returning it:
//!
//! ```
//! use std::error::Error;
//!
//! use rootcause::{compat::boxed_error::IntoBoxedError, prelude::*};
//!
//! struct PrintJob {
//!     last_error: Option<Box<dyn Error + Send + Sync>>,
//! }
//!
//! let report: Report = report!("The printer is offline");
//! let job = PrintJob {
//!     last_error: Some(report.into_boxed_error()),
//! };
//! # assert!(job.last_error.unwrap().to_string().contains("● The printer is offline"));
//! ```

use alloc::boxed::Box;
use core::error::Error;

use rootcause_internals::handlers::{ContextFormattingStyle, ContextHandler, FormattingFunction};

use super::{IntoRootcause, ReportAsError};
use crate::{
    Report,
    markers::{self, Dynamic, Local, SendSync},
};

/// The handler that [`into_rootcause`] uses for boxed errors.
///
/// It uses the formatting of the original error, and shows its sources.
///
/// [`into_rootcause`]: crate::compat::IntoRootcause::into_rootcause
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Copy, Clone, Debug)]
pub struct BoxedErrorHandler;

impl ContextHandler<Box<dyn Error + Send + Sync>> for BoxedErrorHandler {
    fn source(boxed_error: &Box<dyn Error + Send + Sync>) -> Option<&(dyn Error + 'static)> {
        boxed_error.source()
    }

    fn display(
        boxed_error: &Box<dyn Error + Send + Sync>,
        formatter: &mut core::fmt::Formatter<'_>,
    ) -> core::fmt::Result {
        core::fmt::Display::fmt(boxed_error, formatter)
    }

    fn debug(
        boxed_error: &Box<dyn Error + Send + Sync>,
        formatter: &mut core::fmt::Formatter<'_>,
    ) -> core::fmt::Result {
        core::fmt::Debug::fmt(boxed_error, formatter)
    }

    fn preferred_formatting_style(
        _value: &Box<dyn Error + Send + Sync>,
        formatting_function: FormattingFunction,
    ) -> ContextFormattingStyle {
        ContextFormattingStyle::new(formatting_function).with_follow_source(true)
    }
}

impl ContextHandler<Box<dyn Error>> for BoxedErrorHandler {
    fn source(boxed_error: &Box<dyn Error>) -> Option<&(dyn Error + 'static)> {
        boxed_error.source()
    }

    fn display(
        boxed_error: &Box<dyn Error>,
        formatter: &mut core::fmt::Formatter<'_>,
    ) -> core::fmt::Result {
        core::fmt::Display::fmt(boxed_error, formatter)
    }

    fn debug(
        boxed_error: &Box<dyn Error>,
        formatter: &mut core::fmt::Formatter<'_>,
    ) -> core::fmt::Result {
        core::fmt::Debug::fmt(boxed_error, formatter)
    }

    fn preferred_formatting_style(
        _value: &Box<dyn Error>,
        formatting_function: FormattingFunction,
    ) -> ContextFormattingStyle {
        ContextFormattingStyle::new(formatting_function).with_follow_source(true)
    }
}

/// Converts a [`Report`], or a `Result` that contains one, to a boxed error.
///
/// [`From`] is also implemented, so you can use `?` or `.into()` instead. See
/// the [module documentation](self) for an example, and for the type of the
/// boxed error.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
pub trait IntoBoxedError {
    /// The converted type, which is a boxed error, or a `Result` that contains
    /// one.
    type Output;

    /// Converts a report to a boxed error, or the error of a `Result`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    fn into_boxed_error(self) -> Self::Output;
}

impl<C: ?Sized, O> IntoBoxedError for Report<C, O, SendSync> {
    type Output = Box<dyn Error + Send + Sync>;

    fn into_boxed_error(self) -> Self::Output {
        Box::new(ReportAsError(self.into_dynamic().into_cloneable()))
    }
}

impl<C: ?Sized, O> IntoBoxedError for Report<C, O, Local> {
    type Output = Box<dyn Error>;

    fn into_boxed_error(self) -> Self::Output {
        Box::new(ReportAsError(self.into_dynamic().into_cloneable()))
    }
}

impl<T, C: ?Sized, O> IntoBoxedError for Result<T, Report<C, O, SendSync>> {
    type Output = Result<T, Box<dyn Error + Send + Sync>>;

    fn into_boxed_error(self) -> Self::Output {
        self.map_err(|r| r.into_boxed_error())
    }
}

impl<T, C: ?Sized, O> IntoBoxedError for Result<T, Report<C, O, Local>> {
    type Output = Result<T, Box<dyn Error>>;

    fn into_boxed_error(self) -> Self::Output {
        self.map_err(|r| r.into_boxed_error())
    }
}

impl<C: ?Sized, O> From<Report<C, O, SendSync>> for Box<dyn Error + Send + Sync> {
    fn from(report: Report<C, O, SendSync>) -> Self {
        report.into_boxed_error()
    }
}

// Without this, `?` cannot convert the default `Report` in a function that
// returns a `Box<dyn Error>`
impl<C: ?Sized, O> From<Report<C, O, SendSync>> for Box<dyn Error> {
    fn from(report: Report<C, O, SendSync>) -> Self {
        report.into_boxed_error()
    }
}

impl<C: ?Sized, O> From<Report<C, O, Local>> for Box<dyn Error> {
    fn from(report: Report<C, O, Local>) -> Self {
        report.into_boxed_error()
    }
}

impl IntoRootcause for Box<dyn Error + Send + Sync> {
    type Output = Report;

    #[inline(always)]
    fn into_rootcause(self) -> Self::Output {
        Report::new_sendsync_custom::<BoxedErrorHandler>(self).into_dynamic()
    }
}

impl IntoRootcause for Box<dyn Error> {
    type Output = Report<Dynamic, markers::Mutable, Local>;

    #[inline(always)]
    fn into_rootcause(self) -> Self::Output {
        Report::new_local_custom::<BoxedErrorHandler>(self).into_dynamic()
    }
}
