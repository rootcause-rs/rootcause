//! Conversions to and from [`error-stack`] 0.8.x.
//!
//! This requires the `compat-error-stack08` feature. See the
//! [`compat`](crate::compat) module for how to convert errors, and for what a
//! conversion keeps.
//!
//! Unlike the other conversions, these keep the type of the context:
//!
//! - An `error_stack::Report<C>` is converted to a
//!   `Report<error_stack::Report<C>>`.
//! - A `Report<C>` is converted to an `error_stack::Report<ReportAsError<C>>`.
//!
//! If you format a converted report with `{}`, the output contains the contexts
//! of the error-stack report, but not its attachments. Use `{:?}` to include
//! them.
//!
//! # Examples
//!
//! ```
//! # use error_stack08 as error_stack;
//! use std::io;
//!
//! use rootcause::prelude::*;
//!
//! let error = error_stack::Report::new(io::Error::from(io::ErrorKind::NotFound))
//!     .attach("path: avatar.png");
//! let report: Report<error_stack::Report<io::Error>> = error.into_rootcause();
//!
//! let original: &error_stack::Report<io::Error> = report.current_context();
//! assert_eq!(original.current_context().kind(), io::ErrorKind::NotFound);
//!
//! assert!(!report.to_string().contains("path: avatar.png"));
//! assert!(format!("{report:?}").contains("path: avatar.png"));
//! ```
//!
//! The `?` operator only converts a `Report<C>` to an
//! `error_stack::Report<ReportAsError<C>>`. If your function returns another
//! context type, convert the `Result` and then use `change_context`:
//!
//! ```
//! # use error_stack08 as error_stack;
//! use error_stack::ResultExt;
//! use rootcause::{Report, compat::error_stack08::IntoErrorStack, report};
//!
//! #[derive(Debug, thiserror::Error)]
//! #[error("Failed to resize the image")]
//! struct ResizeError;
//!
//! fn decode() -> Result<(), Report> {
//!     Err(report!("Unsupported format"))
//! }
//!
//! fn resize() -> Result<(), error_stack::Report<ResizeError>> {
//!     decode().into_error_stack().change_context(ResizeError)
//! }
//!
//! let error: error_stack::Report<ResizeError> = resize().unwrap_err();
//! assert!(format!("{error:?}").contains("● Unsupported format"));
//! ```
//!
//! [`error-stack`]: ::error_stack08

use core::marker::PhantomData;

use error_stack08 as error_stack;
use rootcause_internals::handlers::ContextHandler;

use crate::{
    Report,
    compat::{IntoRootcause, ReportAsError},
    markers::{self, SendSync},
};

/// The handler that [`into_rootcause`] uses for an [`error_stack::Report`].
///
/// For `{}`, it uses the format `{:#}` of error-stack, which contains all
/// contexts. For `{:?}`, it uses the `{:?}` format of error-stack, which also
/// contains the attachments.
///
/// [`into_rootcause`]: crate::compat::IntoRootcause::into_rootcause
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
pub struct ErrorStackHandler<C>(PhantomData<C>);

impl<C> ContextHandler<error_stack::Report<C>> for ErrorStackHandler<C>
where
    C: core::error::Error + Send + Sync + 'static,
{
    fn source(value: &error_stack::Report<C>) -> Option<&(dyn core::error::Error + 'static)> {
        value.current_context().source()
    }

    fn display(
        value: &error_stack::Report<C>,
        formatter: &mut core::fmt::Formatter<'_>,
    ) -> core::fmt::Result {
        // Only the alternate format includes the contexts below the current one
        write!(formatter, "{value:#}")
    }

    fn debug(
        value: &error_stack::Report<C>,
        formatter: &mut core::fmt::Formatter<'_>,
    ) -> core::fmt::Result {
        core::fmt::Debug::fmt(value, formatter)
    }
}

impl<C> IntoRootcause for error_stack::Report<C>
where
    C: core::error::Error + Send + Sync + 'static,
{
    type Output = crate::Report<Self>;

    fn into_rootcause(self) -> Self::Output {
        Report::new_custom::<ErrorStackHandler<C>>(self)
    }
}

/// Converts a [`Report`], or a `Result` that contains one, to error-stack.
///
/// This is only implemented for [`SendSync`] reports. [`From`] is also
/// implemented, so `?` works in a function that returns an
/// `error_stack::Report<ReportAsError<C>>`. For other context types, see the
/// [module documentation](self).
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
pub trait IntoErrorStack<C: ?Sized> {
    /// The converted type, which is an [`error_stack::Report`], or a `Result`
    /// that contains one.
    type Output;

    /// Converts a report to an [`error_stack::Report`], or the error of a
    /// `Result`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn into_error_stack(self) -> Self::Output;
}

impl<C: ?Sized, O> IntoErrorStack<C> for Report<C, O, SendSync> {
    type Output = error_stack::Report<ReportAsError<C>>;

    fn into_error_stack(self) -> Self::Output {
        error_stack::Report::from(self)
    }
}

impl<T, C: ?Sized, O> IntoErrorStack<C> for Result<T, Report<C, O, SendSync>> {
    type Output = Result<T, error_stack::Report<ReportAsError<C>>>;

    fn into_error_stack(self) -> Self::Output {
        // `#[track_caller]` does not apply to closures, so this cannot use `map_err`
        match self {
            Ok(value) => Ok(value),
            Err(report) => Err(report.into_error_stack()),
        }
    }
}

impl<C: ?Sized, O> From<Report<C, O, markers::SendSync>> for error_stack::Report<ReportAsError<C>> {
    #[track_caller]
    fn from(report: Report<C, O, markers::SendSync>) -> Self {
        error_stack::Report::from(ReportAsError(report.into_cloneable()))
    }
}
