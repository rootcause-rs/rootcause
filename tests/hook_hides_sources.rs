//! Tests that a context hook that only changes the message also hides the
//! sources of the error.

use std::{fmt, io};

use rootcause::{
    ReportRef,
    handlers::{ContextFormattingStyle, FormattingFunction},
    hooks::{Hooks, context_formatter::ContextFormatterHook},
    markers::{Local, Uncloneable},
    prelude::*,
};

#[derive(Debug, thiserror::Error)]
#[error("original message")]
struct Hidden(#[source] io::Error);

#[derive(Debug, thiserror::Error)]
#[error("original message")]
struct Shown(#[source] io::Error);

struct Formatter;

impl ContextFormatterHook<Hidden> for Formatter {
    fn display(
        &self,
        _report: ReportRef<'_, Hidden, Uncloneable, Local>,
        f: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        f.write_str("internal error")
    }

    fn debug(
        &self,
        report: ReportRef<'_, Hidden, Uncloneable, Local>,
        f: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        self.display(report, f)
    }
}

impl ContextFormatterHook<Shown> for Formatter {
    fn preferred_context_formatting_style(
        &self,
        report: ReportRef<'_, Shown, Uncloneable, Local>,
        report_formatting_function: FormattingFunction,
    ) -> ContextFormattingStyle {
        report.preferred_context_formatting_style_unhooked(report_formatting_function)
    }
}

#[test]
fn sources_are_only_shown_on_request() {
    let hidden: Report<Hidden> = report!(Hidden(io::Error::other("secret")));
    let shown: Report<Shown> = report!(Shown(io::Error::other("detail")));
    assert!(hidden.to_string().contains("secret"));

    Hooks::new()
        .context_formatter::<Hidden, _>(Formatter)
        .context_formatter::<Shown, _>(Formatter)
        .install()
        .expect("hooks are already installed");
    for output in [hidden.to_string(), format!("{hidden:?}")] {
        assert!(output.contains("● internal error"));
        assert!(!output.contains("secret") && !output.contains("Caused by"));
    }
    assert!(shown.to_string().contains("detail"));
}
