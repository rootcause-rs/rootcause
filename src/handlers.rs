//! Handlers decide how a context or an attachment is formatted.
//!
//! Each context and attachment has a handler, which is chosen when it is created.
//! Hooks can override it, see [`context_formatter`] and [`attachment_formatter`].
//!
//! # Built-in handlers
//!
//! | Handler          | Output with `{}`          | Output with `{:?}`        | Shows sources |
//! | ---------------- | ------------------------- | ------------------------- | ------------- |
//! | [`Error`]        | `Display` of the value    | `Debug` of the value      | ✅            |
//! | [`Display`]      | `Display` of the value    | `Debug` of the value      | ❌            |
//! | [`struct@Debug`] | The name of the type      | `Debug` of the value      | ❌            |
//! | [`Any`]          | The name of the type      | The name of the type      | ❌            |
//!
//! The `?` operator and [`Report::new`](crate::Report::new) use [`Error`]. The
//! [`report!`](crate::report!) macro uses the first handler in the table that
//! supports the type of the context. In a generic function, this depends on the
//! trait bounds.
//!
//! Methods such as [`context`] and [`attach`] always use [`Display`], so
//! `.context(error)` does not show the sources of `error`. These methods have a
//! variant that ends in `_custom`, where you can choose the handler.
//!
//! # Custom handlers
//!
//! Implement [`ContextHandler`] or [`AttachmentHandler`] to write your own. In
//! addition to the output, a handler can choose:
//!
//! - Whether the `Display` or `Debug` output is used in the report. By default,
//!   this is the same as for the report itself.
//! - For contexts, whether the chain of [sources](core::error::Error::source) is
//!   shown.
//! - For attachments, [where they are placed](AttachmentFormattingPlacement) and
//!   in which order.
//!
//! # Examples
//!
//! ```
//! use std::{fmt, time::Duration};
//!
//! use rootcause::{handlers::AttachmentHandler, prelude::*};
//!
//! // `Duration` does not implement `Display`
//! struct Seconds;
//!
//! impl AttachmentHandler<Duration> for Seconds {
//!     fn display(value: &Duration, f: &mut fmt::Formatter<'_>) -> fmt::Result {
//!         write!(f, "elapsed: {:.1} s", value.as_secs_f64())
//!     }
//!
//!     fn debug(value: &Duration, f: &mut fmt::Formatter<'_>) -> fmt::Result {
//!         fmt::Debug::fmt(value, f)
//!     }
//! }
//!
//! let elapsed = Duration::from_millis(2500);
//! let report: Report = report!("Query timed out").attach_custom::<Seconds, _>(elapsed);
//! assert!(report.to_string().contains("elapsed: 2.5 s"));
//! ```
//!
//! [`context_formatter`]: crate::hooks::context_formatter
//! [`attachment_formatter`]: crate::hooks::attachment_formatter
//! [`context`]: crate::prelude::ResultExt::context
//! [`attach`]: crate::prelude::ResultExt::attach

pub use rootcause_internals::handlers::{
    AttachmentFormattingPlacement, AttachmentFormattingStyle, AttachmentHandler,
    ContextFormattingStyle, ContextHandler, FormattingFunction,
};

/// Formats a context with its `Display` and `Debug` impls, and shows its chain of
/// [sources](core::error::Error::source).
///
/// The default report formatter skips a source if its message is already part of the
/// message above it. This is common with `{:?}`, because a derived `Debug` impl
/// includes the source.
///
/// This handler can only be used for contexts.
///
/// # Examples
///
/// ```
/// use std::io;
///
/// use rootcause::prelude::*;
///
/// #[derive(Debug, thiserror::Error)]
/// #[error("Upload failed")]
/// struct UploadError(#[source] io::Error);
///
/// let error = UploadError(io::Error::other("quota exceeded"));
/// // `context` would not show the source
/// let report: Report<UploadError> =
///     report!("Failed to delete old backups").context_custom::<handlers::Error, _>(error);
/// assert!(report.to_string().contains("quota exceeded"));
/// ```
#[derive(Copy, Clone)]
pub struct Error;

impl<C> ContextHandler<C> for Error
where
    C: core::error::Error,
{
    fn source(context: &C) -> Option<&(dyn core::error::Error + 'static)> {
        context.source()
    }

    fn display(context: &C, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(context, f)
    }

    fn debug(context: &C, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(context, f)
    }

    fn preferred_formatting_style(
        _value: &C,
        report_formatting_function: FormattingFunction,
    ) -> ContextFormattingStyle {
        ContextFormattingStyle::new(report_formatting_function).with_follow_source(true)
    }
}

/// Formats a value with its `Display` and `Debug` impls.
///
/// Unlike [`Error`], this does not show the
/// [source](core::error::Error::source) of the value.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Copy, Clone)]
pub struct Display;

impl<C> ContextHandler<C> for Display
where
    C: core::fmt::Display + core::fmt::Debug,
{
    fn source(_context: &C) -> Option<&(dyn core::error::Error + 'static)> {
        None
    }

    fn display(context: &C, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(context, f)
    }

    fn debug(context: &C, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(context, f)
    }
}

impl<A> AttachmentHandler<A> for Display
where
    A: core::fmt::Display + core::fmt::Debug,
{
    fn display(context: &A, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(context, f)
    }

    fn debug(context: &A, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(context, f)
    }
}

/// Formats a value with its `Debug` impl when the report is formatted with `{:?}`.
///
/// With `{}`, the output is the name of the type.
///
/// # Examples
///
/// ```
/// use rootcause::prelude::*;
///
/// #[derive(Debug)]
/// struct Headers {
///     content_length: usize,
/// }
///
/// let headers = Headers { content_length: 0 };
/// let report: Report = report!("Empty response").attach_custom::<handlers::Debug, _>(headers);
/// assert!(format!("{report}").contains("Attachment of type"));
/// assert!(format!("{report:?}").contains("Headers { content_length: 0 }"));
/// ```
#[derive(Copy, Clone)]
pub struct Debug;

impl<C> ContextHandler<C> for Debug
where
    C: core::fmt::Debug,
{
    fn source(_context: &C) -> Option<&(dyn core::error::Error + 'static)> {
        None
    }

    fn display(_context: &C, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Context of type `{}`", core::any::type_name::<C>())
    }

    fn debug(context: &C, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(context, f)
    }
}

impl<A> AttachmentHandler<A> for Debug
where
    A: core::fmt::Debug,
{
    fn display(_context: &A, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Attachment of type `{}`", core::any::type_name::<A>())
    }

    fn debug(context: &A, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(context, f)
    }
}

/// Formats a value of any type as the name of the type.
///
/// # Examples
///
/// ```
/// use rootcause::prelude::*;
///
/// #[derive(Debug)]
/// struct ApiKey(String);
///
/// // The output only contains the type name. Use `downcast_inner` to read the key
/// let key = ApiKey(String::from("s3cr3t"));
/// let report: Report = report!("Unauthorized").attach_custom::<handlers::Any, _>(key);
/// let output: String = format!("{report:?}");
/// assert!(output.contains("ApiKey") && !output.contains("s3cr3t"));
/// ```
#[derive(Copy, Clone)]
pub struct Any;

impl<A> AttachmentHandler<A> for Any {
    fn display(_context: &A, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "An object of type {}", core::any::type_name::<A>())
    }

    fn debug(_context: &A, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "An object of type {}", core::any::type_name::<A>())
    }
}

impl<C> ContextHandler<C> for Any {
    fn source(_context: &C) -> Option<&(dyn core::error::Error + 'static)> {
        None
    }

    fn display(_context: &C, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "An object of type {}", core::any::type_name::<C>())
    }

    fn debug(_context: &C, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "An object of type {}", core::any::type_name::<C>())
    }
}
