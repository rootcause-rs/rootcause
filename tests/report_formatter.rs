//! Tests for the exact output of the default report formatter.

use std::fmt;

use rootcause::{
    handlers::{
        self, AttachmentFormattingPlacement, AttachmentFormattingStyle, AttachmentHandler,
        ContextFormattingStyle, ContextHandler, FormattingFunction,
    },
    hooks::builtin_hooks::report_formatter::DefaultReportFormatter,
    markers::{Mutable, SendSync},
    prelude::*,
    report_attachment::ReportAttachment,
    report_attachments::ReportAttachments,
    report_collection::ReportCollection,
};

type AnyReport = Report<rootcause::markers::Dynamic, Mutable, SendSync>;

/// Creates a report without any location, to get the same output every time
fn node(
    context: &'static str,
    attachments: Vec<ReportAttachment>,
    children: Vec<AnyReport>,
) -> AnyReport {
    Report::from_parts_unhooked::<handlers::Display>(
        context,
        children.into_iter().map(Report::into_cloneable).collect(),
        attachments.into_iter().collect::<ReportAttachments>(),
    )
    .into_dynamic()
}

fn inline(value: &'static str) -> ReportAttachment {
    ReportAttachment::new_sendsync(value).into_dynamic()
}

struct Opaque;
struct Hidden;

macro_rules! placement_handler {
    ($handler:ident) => {
        impl AttachmentHandler<&'static str> for $handler {
            fn display(value: &&'static str, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(value)
            }
            fn debug(value: &&'static str, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(value)
            }
            fn preferred_formatting_style(
                _value: &&'static str,
                function: FormattingFunction,
            ) -> AttachmentFormattingStyle {
                AttachmentFormattingStyle::new(function)
                    .with_placement(AttachmentFormattingPlacement::$handler)
            }
        }
    };
}
placement_handler!(Opaque);
placement_handler!(Hidden);

fn opaque() -> ReportAttachment {
    ReportAttachment::new_sendsync_custom::<Opaque>("opaque").into_dynamic()
}

fn hidden() -> ReportAttachment {
    ReportAttachment::new_sendsync_custom::<Hidden>("hidden").into_dynamic()
}

#[derive(Debug)]
struct Chain(u32);

impl fmt::Display for Chain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "level {}", self.0)
    }
}

impl std::error::Error for Chain {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self.0 {
            1 => Some(&Chain(2)),
            2 => Some(&Chain(3)),
            _ => None,
        }
    }
}

struct OneSource;

impl ContextHandler<Chain> for OneSource {
    fn source(value: &Chain) -> Option<&(dyn std::error::Error + 'static)> {
        std::error::Error::source(value)
    }
    fn display(value: &Chain, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(value, f)
    }
    fn debug(value: &Chain, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(value, f)
    }
    fn preferred_formatting_style(
        _value: &Chain,
        function: FormattingFunction,
    ) -> ContextFormattingStyle {
        ContextFormattingStyle::new(function)
            .with_follow_source(true)
            .with_follow_source_depth(Some(1))
    }
}

fn chain(attachments: Vec<ReportAttachment>) -> AnyReport {
    Report::from_parts_unhooked::<OneSource>(
        Chain(1),
        ReportCollection::new(),
        attachments.into_iter().collect::<ReportAttachments>(),
    )
    .into_dynamic()
}

#[track_caller]
fn check(report: &AnyReport, expected: &[&str]) {
    check_output(&report.to_string(), expected);
}

#[track_caller]
fn check_output(output: &str, expected: &[&str]) {
    let lines: Vec<&str> = output.trim_start_matches('\n').lines().collect();
    assert_eq!(lines, expected, "\n{output}");
}

#[test]
fn empty_context_keeps_its_own_node() {
    let report = node("outer", vec![], vec![node("", vec![inline("a")], vec![])]);
    check(&report, &[" ● outer", " │", " ● ", " ╰ a"]);
}

#[test]
fn empty_attachment_is_shown() {
    let report = node("ctx", vec![inline("a"), inline("")], vec![]);
    check(&report, &[" ● ctx", " ├ a", " ╰ "]);
}

#[test]
fn width_and_precision_do_not_affect_lines() {
    let report = node("context", vec![inline("attachment")], vec![]);
    assert_eq!(format!("{report:.3}"), format!("{report}"));
    assert_eq!(format!("{report:>20}"), format!("{report}"));
}

#[test]
fn opaque_notice_is_the_only_last_item() {
    let report = node("ctx", vec![inline("a"), opaque()], vec![]);
    check(
        &report,
        &[" ● ctx", " ├ a", " ╰ 1 additional opaque attachment"],
    );
}

#[test]
fn hidden_attachments_do_not_affect_source_chain() {
    let expected = [
        " ● level 1",
        "   ╰ Caused by:",
        "     ├ level 2",
        "     ╰ note: 1 error(s) omitted from source chain.",
    ];
    check(&chain(vec![]), &expected);
    check(&chain(vec![hidden()]), &expected);
}

#[test]
fn source_chain_config_is_used() {
    let mut formatter = DefaultReportFormatter::UNICODE;
    formatter.source_chain_omitted_formatting.prefix = "omitted: ";
    formatter.source_chain_separator = Some("---\n");

    let report = chain(vec![inline("a")]);
    check_output(
        &report.format_with(&formatter).to_string(),
        &[
            " ● level 1",
            " │ ╰ Caused by:",
            " │   ├ level 2",
            " │   omitted: 1 error(s) omitted from source chain.",
            " ---",
            " ╰ a",
        ],
    );
}
