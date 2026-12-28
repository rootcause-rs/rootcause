//! The context and attachment types of preformatted reports.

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

/// A context that only contains the output of the original one.
///
/// It is created by the [methods of this crate](crate#choosing-a-method). It
/// contains the output for `{}` and `{:?}`, the preferred formatting style, and
/// the output of the [sources](core::error::Error::source).
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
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

    /// Returns the [`TypeId`] of the original context.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::{any::TypeId, io};
    ///
    /// use rootcause::prelude::*;
    /// use rootcause_preformat::{PreformatReportExt, PreformattedContext};
    ///
    /// let report: Report<io::Error> = report!(io::Error::other("The disk is full"));
    /// let preformatted: Report<PreformattedContext> = report.preformat();
    /// let type_id: TypeId = preformatted.current_context().original_type_id();
    /// assert_eq!(type_id, TypeId::of::<io::Error>());
    /// ```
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

/// An attachment that only contains the output of the original one.
///
/// It is created when you preformat a
/// [report](crate::PreformatReportExt::preformat) or a [single
/// attachment](crate::PreformatAttachmentExt::preformat). It contains the output
/// for `{}` and `{:?}`, and the preferred formatting style.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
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

    /// Returns the [`TypeId`] of the original attachment.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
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
