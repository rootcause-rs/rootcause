//! Tests the options in `ROOTCAUSE_TRACING`.
//!
//! The environment variable is only read once, so this is a separate test
//! binary with a single test.

use rootcause::{hooks::Hooks, markers::Local, prelude::*};
use rootcause_tracing::SpanCollector;
use tracing::Span;
use tracing_subscriber::Registry;

fn has_span<C: ?Sized, T>(report: &Report<C, rootcause::markers::Mutable, T>) -> bool {
    report
        .attachments()
        .iter()
        .any(|attachment| attachment.downcast_inner::<Span>().is_some())
}

#[test]
fn options_with_spaces() {
    // SAFETY: This is the only test in this binary, and no other threads access
    // the environment
    unsafe { std::env::set_var("ROOTCAUSE_TRACING", "unknown, leafs") };

    let mut collector = SpanCollector::new();
    assert!(!collector.capture_span_for_reports_with_children);
    Hooks::new()
        .report_creation_hook(collector)
        .install()
        .expect("hooks are already installed");

    tracing::subscriber::with_default(Registry::default(), || {
        assert!(!has_span::<_, _>(&report!("outside of a span")));

        let _span = tracing::info_span!("span").entered();
        let report: Report = report!("leaf");
        assert!(has_span(&report));
        assert!(!has_span(&report.context("parent")));
        let local: Report<_, _, Local> = Report::new_local_custom::<handlers::Display>("local");
        assert!(has_span(&local));

        collector.capture_span_for_reports_with_children = true;
        let previous = Hooks::new().report_creation_hook(collector).replace();
        // Free the previous hooks, because Miri reports a leak otherwise.
        // SAFETY: There is only one test, and it is not creating or formatting a report
        unsafe { previous.expect("hooks were installed above").reclaim() };
        assert!(has_span(&report!("leaf").context("parent")));
    });
}
