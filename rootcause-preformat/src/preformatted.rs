//! Preformatted context and attachment storage types.
//!
//! See the [crate-level documentation](crate) for an overview of preformatting
//! and the extension traits that produce these types.
//!
//! # Non-Send/Sync Example
//!
//! ```
//! use core::cell::Cell;
//!
//! use rootcause::{
//!     markers::{Local, SendSync},
//!     prelude::*,
//! };
//! use rootcause_preformat::{PreformatReportExt, PreformattedContext};
//!
//! // Cell is !Send and !Sync
//! #[derive(Debug)]
//! struct LocalError {
//!     counter: Cell<u32>,
//! }
//!
//! impl core::fmt::Display for LocalError {
//!     fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
//!         write!(f, "Local error: {}", self.counter.get())
//!     }
//! }
//!
//! let local_report: Report<LocalError, _, Local> = report!(LocalError {
//!     counter: Cell::new(42)
//! });
//!
//! // Preformat to make it Send + Sync
//! let send_sync_report: Report<PreformattedContext, _, SendSync> = local_report.preformat();
//!
//! // Now it can be sent across threads
//! // std::thread::spawn(move || { ... send_sync_report ... });
//! ```

use alloc::{boxed::Box, format, string::String};
use core::any::TypeId;

use rootcause::{
    ReportRef,
    handlers::{
        AttachmentFormattingStyle, AttachmentHandler, ContextFormattingStyle, ContextHandler,
    },
    hooks::attachment_formatter::AttachmentParent,
    report_attachment::ReportAttachmentRef,
};

/// A context that has been preformatted into `String`s for both
/// [`Display`](core::fmt::Display) and [`Debug`](core::fmt::Debug).
///
/// This type stores the formatted output of a context along with metadata about
/// the original type and preferred formatting styles. It's created
/// automatically by [`PreformatReportExt::preformat`] and should not typically
/// be constructed manually.
///
/// # Stored Information
///
/// - The original type's [`TypeId`] (accessible via [`original_type_id`])
/// - Preformatted [`Display`](core::fmt::Display) output as a `String`
/// - Preformatted [`Debug`](core::fmt::Debug) output as a `String`
/// - Preferred formatting styles for both [`Display`](core::fmt::Display)
///   and [`Debug`](core::fmt::Debug)
///
/// # Examples
///
/// ```
/// use core::any::TypeId;
///
/// use rootcause::prelude::*;
/// use rootcause_preformat::{PreformatReportExt, PreformattedContext};
///
/// #[derive(Debug)]
/// struct MyError;
/// impl core::fmt::Display for MyError {
///     fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
///         write!(f, "my error")
///     }
/// }
///
/// let original: Report<MyError> = report!(MyError);
/// let original_type_id = TypeId::of::<MyError>();
///
/// let preformatted: Report<PreformattedContext> = original.preformat();
///
/// // The preformatted context remembers its original type
/// assert_eq!(
///     preformatted.current_context().original_type_id(),
///     original_type_id
/// );
/// ```
///
/// [`PreformatReportExt::preformat`]: crate::PreformatReportExt::preformat
/// [`original_type_id`]: PreformattedContext::original_type_id
/// [`TypeId`]: core::any::TypeId
pub struct PreformattedContext {
    original_type_id: TypeId,
    display: String,
    debug: String,
    source: Option<Box<PreformattedSource>>,
    display_preferred_formatting_style: ContextFormattingStyle,
    debug_preferred_formatting_style: ContextFormattingStyle,
}

impl PreformattedContext {
    pub(crate) fn new_from_context<C: ?Sized, O, T>(report: ReportRef<'_, C, O, T>) -> Self {
        Self {
            original_type_id: report.current_context_type_id(),
            display: format!("{}", report.format_current_context()),
            debug: format!("{:?}", report.format_current_context()),
            source: report
                .current_context_error_source()
                .map(PreformattedSource::new),
            display_preferred_formatting_style: report.preferred_context_formatting_style(
                rootcause::handlers::FormattingFunction::Display,
            ),
            debug_preferred_formatting_style: report
                .preferred_context_formatting_style(rootcause::handlers::FormattingFunction::Debug),
        }
    }

    /// Get the [`TypeId`] of the original context type before it was
    /// preformatted.
    ///
    /// This can be useful for debugging or for implementing custom logic based
    /// on the original type, even though the actual type has been erased.
    ///
    /// # Examples
    ///
    /// ```
    /// use core::any::TypeId;
    ///
    /// use rootcause::prelude::*;
    /// use rootcause_preformat::{PreformatReportExt, PreformattedContext};
    ///
    /// #[derive(Debug)]
    /// struct DatabaseError {
    ///     code: i32,
    /// }
    ///
    /// impl core::fmt::Display for DatabaseError {
    ///     fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    ///         write!(f, "Database error: {}", self.code)
    ///     }
    /// }
    ///
    /// let report: Report<DatabaseError> = report!(DatabaseError { code: 404 });
    /// let preformatted: Report<PreformattedContext> = report.preformat();
    ///
    /// // Even though the type is now PreformattedContext, we can still check
    /// // what the original type was
    /// assert_eq!(
    ///     preformatted.current_context().original_type_id(),
    ///     TypeId::of::<DatabaseError>()
    /// );
    /// ```
    ///
    /// [`TypeId`]: core::any::TypeId
    pub fn original_type_id(&self) -> TypeId {
        self.original_type_id
    }
}

/// A preformatted copy of an error in the source chain of a context.
struct PreformattedSource {
    display: String,
    debug: String,
    source: Option<Box<PreformattedSource>>,
}

impl PreformattedSource {
    fn new(error: &(dyn core::error::Error + 'static)) -> Box<Self> {
        Box::new(Self {
            display: format!("{error}"),
            debug: format!("{error:?}"),
            source: error.source().map(Self::new),
        })
    }
}

impl core::fmt::Display for PreformattedSource {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(&self.display)
    }
}

impl core::fmt::Debug for PreformattedSource {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(&self.debug)
    }
}

impl core::error::Error for PreformattedSource {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        let source = self.source.as_deref()?;
        Some(source)
    }
}

/// An attachment that has been preformatted into `String`s for both
/// [`Display`](core::fmt::Display) and [`Debug`](core::fmt::Debug).
///
/// This type stores the formatted output of an attachment along with metadata
/// about the original type and preferred formatting styles. It's created
/// automatically by [`PreformatReportExt::preformat`] and should not typically
/// be constructed manually.
///
/// # Stored Information
///
/// - The original type's [`TypeId`] (accessible via [`original_type_id`])
/// - Preformatted [`Display`](core::fmt::Display) output as a `String`
/// - Preformatted [`Debug`](core::fmt::Debug) output as a `String`
/// - Preferred formatting styles for both [`Display`](core::fmt::Display)
///   and [`Debug`](core::fmt::Debug)
///
/// # Examples
///
/// ```
/// use rootcause::prelude::*;
/// use rootcause_preformat::PreformatReportExt;
///
/// // When a report is preformatted, all attachments become PreformattedAttachment
/// let report: Report = report!("error").attach("some data");
/// let preformatted = report.preformat();
///
/// // All attachments in a preformatted report are PreformattedAttachment
/// // They preserve information about their original types
/// for attachment in preformatted.attachments().iter() {
///     // Each attachment remembers its original type through original_type_id()
///     let _original_type = attachment.inner_type_id();
/// }
/// ```
///
/// [`PreformatReportExt::preformat`]: crate::PreformatReportExt::preformat
/// [`original_type_id`]: PreformattedAttachment::original_type_id
/// [`TypeId`]: core::any::TypeId
pub struct PreformattedAttachment {
    original_type_id: TypeId,
    display: String,
    debug: String,
    display_preferred_formatting_style: AttachmentFormattingStyle,
    debug_preferred_formatting_style: AttachmentFormattingStyle,
}

impl PreformattedAttachment {
    /// The parent is `None` if the attachment is not preformatted as a part of a
    /// report.
    pub(crate) fn new_from_attachment<A>(
        attachment: ReportAttachmentRef<'_, A>,
        parent: Option<AttachmentParent<'_>>,
    ) -> Self
    where
        A: ?Sized,
    {
        let (display, debug) = match parent {
            Some(parent) => {
                let formatted = attachment.format_inner_with_parent(parent);
                (format!("{formatted}"), format!("{formatted:?}"))
            }
            None => {
                let formatted = attachment.format_inner();
                (format!("{formatted}"), format!("{formatted:?}"))
            }
        };
        Self {
            original_type_id: attachment.inner_type_id(),
            display,
            debug,
            display_preferred_formatting_style: attachment
                .preferred_formatting_style(rootcause::handlers::FormattingFunction::Display),
            debug_preferred_formatting_style: attachment
                .preferred_formatting_style(rootcause::handlers::FormattingFunction::Debug),
        }
    }

    /// Get the [`TypeId`] of the original attachment type before it was
    /// preformatted.
    ///
    /// This can be useful for debugging or for implementing custom logic based
    /// on the original attachment type, even though the actual type has
    /// been erased.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    /// use rootcause_preformat::{PreformatReportExt, PreformattedAttachment};
    ///
    /// let report: Report = report!("error").attach(42u32);
    /// let preformatted = report.preformat();
    ///
    /// // After preformatting, all attachments are PreformattedAttachment
    /// // They preserve the original type information
    /// for attachment in preformatted.attachments().iter() {
    ///     // Each PreformattedAttachment can tell you what type it originally was
    ///     if let Some(preformatted) = attachment.downcast_inner::<PreformattedAttachment>() {
    ///         let original_type = preformatted.original_type_id();
    ///         // Can check if it was a specific type, e.g.:
    ///         // if original_type == TypeId::of::<u32>() { ... }
    ///     }
    /// }
    /// ```
    ///
    /// [`TypeId`]: core::any::TypeId
    pub fn original_type_id(&self) -> TypeId {
        self.original_type_id
    }
}

/// Internal handler for preformatted contexts and attachments.
///
/// This handler is automatically registered for [`PreformattedContext`] and
/// [`PreformattedAttachment`] types. It retrieves the pre-stored formatted
/// strings rather than performing any formatting at display time.
///
/// [`Report::preformat`]: crate::Report::preformat
pub(crate) struct PreformattedHandler;

impl ContextHandler<PreformattedContext> for PreformattedHandler {
    fn source(value: &PreformattedContext) -> Option<&(dyn core::error::Error + 'static)> {
        let source = value.source.as_deref()?;
        Some(source)
    }

    fn display(
        value: &PreformattedContext,
        formatter: &mut core::fmt::Formatter<'_>,
    ) -> core::fmt::Result {
        formatter.write_str(&value.display)
    }

    fn debug(
        value: &PreformattedContext,
        formatter: &mut core::fmt::Formatter<'_>,
    ) -> core::fmt::Result {
        formatter.write_str(&value.debug)
    }

    fn preferred_formatting_style(
        value: &PreformattedContext,
        report_formatting_function: rootcause::handlers::FormattingFunction,
    ) -> ContextFormattingStyle {
        match report_formatting_function {
            rootcause::handlers::FormattingFunction::Display => {
                value.display_preferred_formatting_style
            }
            rootcause::handlers::FormattingFunction::Debug => {
                value.debug_preferred_formatting_style
            }
        }
    }
}

impl AttachmentHandler<PreformattedAttachment> for PreformattedHandler {
    fn display(
        value: &PreformattedAttachment,
        formatter: &mut core::fmt::Formatter<'_>,
    ) -> core::fmt::Result {
        formatter.write_str(&value.display)
    }

    fn debug(
        value: &PreformattedAttachment,
        formatter: &mut core::fmt::Formatter<'_>,
    ) -> core::fmt::Result {
        formatter.write_str(&value.debug)
    }

    fn preferred_formatting_style(
        value: &PreformattedAttachment,
        report_formatting_function: rootcause::handlers::FormattingFunction,
    ) -> AttachmentFormattingStyle {
        match report_formatting_function {
            rootcause::handlers::FormattingFunction::Display => {
                value.display_preferred_formatting_style
            }
            rootcause::handlers::FormattingFunction::Debug => {
                value.debug_preferred_formatting_style
            }
        }
    }
}
