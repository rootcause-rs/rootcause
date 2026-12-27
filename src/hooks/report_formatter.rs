//! Hooks that change the layout of all reports.
//!
//! The default is [`DefaultReportFormatter::UNICODE`]. There are also styles
//! with colors and with only ASCII characters. For a completely different
//! output, such as JSON or a single line, implement [`ReportFormatter`].
//!
//! Install a formatter with [`Hooks::report_formatter`] to use it for all
//! reports, or pass it to [`Report::format_with`] to use it once. If a program
//! prints reports to both a terminal and a log file, install the formatter for
//! the terminal, and use `format_with` for the log file:
//!
//! ```
//! use rootcause::{hooks::builtin_hooks::report_formatter::DefaultReportFormatter, prelude::*};
//!
//! let report: Report = report!("Connection lost");
//! assert!(report.to_string().contains("● Connection lost"));
//!
//! let ascii = report.format_with(&DefaultReportFormatter::ASCII).to_string();
//! assert!(ascii.contains("o  Connection lost"));
//! ```
//!
//! To change how the values of one type are formatted, use a [`context_formatter`]
//! or an [`attachment_formatter`] instead.
//!
//! [`Hooks::report_formatter`]: crate::hooks::Hooks::report_formatter
//! [`Report::format_with`]: crate::Report::format_with
//! [`DefaultReportFormatter::UNICODE`]: crate::hooks::builtin_hooks::report_formatter::DefaultReportFormatter::UNICODE
//! [`context_formatter`]: crate::hooks::context_formatter
//! [`attachment_formatter`]: crate::hooks::attachment_formatter

use core::fmt;

use rootcause_internals::handlers::FormattingFunction;

use crate::{
    ReportRef,
    hooks::{HookData, builtin_hooks::report_formatter::DefaultReportFormatter, use_hooks},
    markers::{Dynamic, Local, Uncloneable},
};

/// A formatter for whole reports.
///
/// An implementation is responsible for the complete output, including the children
/// and attachments. The context and attachment formatter hooks only apply if it
/// uses these methods:
///
/// - [`format_current_context`] and [`format_inner_with_parent`] return the text.
/// - [`preferred_context_formatting_style`] and [`preferred_formatting_style`]
///   return whether to use `{}` or `{:?}`, whether to show the sources, and the
///   placement and priority of each attachment. A formatter that ignores them also
///   shows attachments that should be hidden.
///
/// The source code of [`DefaultReportFormatter`] is a complete example.
///
/// [`format_current_context`]: ReportRef::format_current_context
/// [`preferred_context_formatting_style`]: ReportRef::preferred_context_formatting_style
/// [`preferred_formatting_style`]: crate::report_attachment::ReportAttachmentRef::preferred_formatting_style
/// [`format_inner_with_parent`]: crate::report_attachment::ReportAttachmentRef::format_inner_with_parent
///
/// # Examples
///
/// A formatter for a log file, which prints the contexts on one line and leaves out
/// the attachments. To keep it short, it ignores the preferred styles:
///
/// ```
/// use std::fmt;
///
/// use rootcause::{
///     ReportRef,
///     handlers::FormattingFunction,
///     hooks::report_formatter::ReportFormatter,
///     markers::{Dynamic, Local, Uncloneable},
///     prelude::*,
/// };
///
/// #[derive(Debug)]
/// struct SingleLine;
///
/// impl ReportFormatter for SingleLine {
///     fn format_reports(
///         &self,
///         reports: &[ReportRef<'_, Dynamic, Uncloneable, Local>],
///         f: &mut fmt::Formatter<'_>,
///         _report_formatting_function: FormattingFunction,
///     ) -> fmt::Result {
///         for (i, report) in reports.iter().enumerate() {
///             if i > 0 {
///                 write!(f, "; ")?;
///             }
///             let mut line = report.format_current_context().to_string();
///             for child in report.iter_sub_reports() {
///                 line += &format!(": {}", child.format_current_context());
///             }
///             write!(f, "{}", line.replace('\n', " "))?;
///         }
///         Ok(())
///     }
/// }
///
/// let report: Report<&str> = report!("Connection lost").context("Failed to load the user");
/// assert_eq!(
///     report.format_with(&SingleLine).to_string(),
///     "Failed to load the user: Connection lost"
/// );
/// ```
pub trait ReportFormatter: 'static + Send + Sync + fmt::Debug {
    /// Formats one or more reports that do not have a common parent.
    ///
    /// This is called with all of the reports when a
    /// [`ReportCollection`](crate::report_collection::ReportCollection) is
    /// formatted.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    fn format_reports(
        &self,
        reports: &[ReportRef<'_, Dynamic, Uncloneable, Local>],
        formatter: &mut fmt::Formatter<'_>,
        report_formatting_function: FormattingFunction,
    ) -> fmt::Result;

    /// Formats a single report.
    ///
    /// The default implementation calls
    /// [`format_reports`](Self::format_reports) with one report. Override it if
    /// a single report needs a different layout than a collection.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    fn format_report(
        &self,
        report: ReportRef<'_, Dynamic, Uncloneable, Local>,
        formatter: &mut fmt::Formatter<'_>,
        report_formatting_function: FormattingFunction,
    ) -> fmt::Result {
        self.format_reports(&[report], formatter, report_formatting_function)
    }
}

pub(crate) fn format_report(
    report: ReportRef<'_, Dynamic, Uncloneable, Local>,
    formatter: &mut fmt::Formatter<'_>,
    report_formatting_function: FormattingFunction,
) -> fmt::Result {
    use_hooks(|hook_data: Option<&HookData>| {
        if let Some(hook_data) = hook_data
            && let Some(hook) = &hook_data.report_formatter
        {
            hook.format_report(report, formatter, report_formatting_function)
        } else {
            DefaultReportFormatter::DEFAULT.format_report(
                report,
                formatter,
                report_formatting_function,
            )
        }
    })
}

pub(crate) fn format_reports(
    reports: &[ReportRef<'_, Dynamic, Uncloneable, Local>],
    formatter: &mut fmt::Formatter<'_>,
    report_formatting_function: FormattingFunction,
) -> fmt::Result {
    use_hooks(|hook_data: Option<&HookData>| {
        if let Some(hook_data) = hook_data
            && let Some(hook) = &hook_data.report_formatter
        {
            hook.format_reports(reports, formatter, report_formatting_function)
        } else {
            DefaultReportFormatter::DEFAULT.format_reports(
                reports,
                formatter,
                report_formatting_function,
            )
        }
    })
}
