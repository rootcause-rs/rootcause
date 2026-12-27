//! Tests for how the default formatter shows the source chain of errors.

use std::{error::Error, fmt};

use rootcause::{
    Report,
    handlers::{self, ContextFormattingStyle, ContextHandler, FormattingFunction},
    markers::{Mutable, SendSync},
    report_attachments::ReportAttachments,
    report_collection::ReportCollection,
};

#[derive(Debug)]
struct Chain {
    message: &'static str,
    source: Option<Box<Chain>>,
}

impl fmt::Display for Chain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message)
    }
}

impl Error for Chain {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        let source = self.source.as_deref()?;
        Some(source)
    }
}

fn chain(messages: &[&'static str]) -> Chain {
    Chain {
        message: messages[0],
        source: (messages.len() > 1).then(|| Box::new(chain(&messages[1..]))),
    }
}

/// Creates a report without any location, to get the same output every time
fn unhooked<H: ContextHandler<Chain>>(
    messages: &[&'static str],
) -> Report<Chain, Mutable, SendSync> {
    Report::from_parts_unhooked::<H>(
        chain(messages),
        ReportCollection::new(),
        ReportAttachments::new(),
    )
}

#[test]
fn sources_are_shown_by_default() {
    let report = unhooked::<handlers::Error>(&["request failed", "connect error", "refused"]);
    assert_eq!(
        report.to_string().trim(),
        "\
● request failed
   ╰ Caused by:
     ├ connect error
     ╰ refused"
    );
}

#[test]
fn repeated_sources_are_skipped() {
    let report = unhooked::<handlers::Error>(&["load: parse: eof", "parse: eof", "eof"]);
    assert_eq!(report.to_string().trim(), "● load: parse: eof");

    // Only what is directly above counts, and skipped sources are not included
    let report = unhooked::<handlers::Error>(&["a1: b2", "b2", "c3: d4", "d4", "a1"]);
    assert_eq!(
        report.to_string().trim(),
        "\
● a1: b2
   ╰ Caused by:
     ├ c3: d4
     ╰ a1"
    );
}

#[test]
fn derived_debug_output_does_not_repeat_sources() {
    let report = unhooked::<handlers::Error>(&["outer", "inner"]);
    assert!(!format!("{report:?}").contains("Caused by:"));
}

#[test]
fn depth_limit_counts_omitted_sources() {
    struct Limited;
    impl ContextHandler<Chain> for Limited {
        fn source(value: &Chain) -> Option<&(dyn Error + 'static)> {
            value.source()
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
            ContextFormattingStyle {
                function,
                follow_source: true,
                follow_source_depth: Some(1),
            }
        }
    }

    let report = unhooked::<Limited>(&["one", "two", "three", "four"]);
    assert_eq!(
        report.to_string().trim(),
        "\
● one
   ╰ Caused by:
     ├ two
     ╰ note: 2 error(s) omitted from source chain."
    );
}

#[test]
fn boxed_errors_show_sources() {
    use rootcause::compat::IntoRootcause;

    let error: Box<dyn Error + Send + Sync> = Box::new(chain(&["outer", "inner"]));
    let output = error.into_rootcause().to_string();
    assert!(
        output.contains("Caused by:") && output.contains("inner"),
        "{output}"
    );
}

#[cfg(feature = "compat-anyhow1")]
#[test]
fn anyhow_shows_sources() {
    use rootcause::compat::IntoRootcause;

    let report = anyhow::anyhow!("root").context("top").into_rootcause();
    let output = report.to_string();
    assert!(
        output.contains("Caused by:") && output.contains("root"),
        "{output}"
    );
    // anyhow's own `Debug` output already contains the chain
    assert_eq!(format!("{report:?}").matches("Caused by:").count(), 1);
}

#[cfg(feature = "compat-eyre06")]
#[test]
fn eyre_shows_sources() {
    use rootcause::compat::IntoRootcause;

    let report = eyre::eyre!("root").wrap_err("top").into_rootcause();
    let output = report.to_string();
    assert!(
        output.contains("Caused by:") && output.contains("root"),
        "{output}"
    );
}

#[cfg(feature = "compat-error-stack08")]
#[test]
fn error_stack_shows_all_contexts() {
    use rootcause::compat::IntoRootcause;

    let report = error_stack08::Report::new(chain(&["root"])).change_context(chain(&["top"]));
    let output = report.into_rootcause().to_string();
    assert!(output.contains("top: root"), "{output}");
}
