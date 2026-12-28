//! Tests the options in `ROOTCAUSE_BACKTRACE`.
//!
//! The environment variables are only read once, so this is a separate test
//! binary with a single test.

use rootcause::{hooks::Hooks, markers::Local, prelude::*};
use rootcause_backtrace::{Backtrace, BacktraceCollector};

fn has_backtrace<C: ?Sized, T>(report: &Report<C, rootcause::markers::Mutable, T>) -> bool {
    report
        .attachments()
        .iter()
        .any(|attachment| attachment.downcast_inner::<Backtrace>().is_some())
}

#[test]
fn options_with_spaces() {
    // SAFETY: This is the only test in this binary, and no other threads access
    // the environment
    unsafe {
        std::env::remove_var("RUST_BACKTRACE");
        std::env::set_var("ROOTCAUSE_BACKTRACE", "leafs, full_paths");
    }

    let mut collector = BacktraceCollector::new_from_env();
    assert!(collector.enabled);
    assert!(collector.filter.show_full_path);
    assert!(!collector.capture_backtrace_for_reports_with_children);

    Hooks::new()
        .report_creation_hook(collector)
        .install()
        .expect("hooks are already installed");
    let report: Report = report!("leaf");
    assert!(has_backtrace(&report));
    let report: Report<&str> = report.context("parent");
    assert!(!has_backtrace(&report));
    let local: Report<_, _, Local> = Report::new_local_custom::<handlers::Display>("local");
    assert!(has_backtrace(&local));

    collector.capture_backtrace_for_reports_with_children = true;
    let previous = Hooks::new().report_creation_hook(collector).replace();
    // Free the previous hooks, because Miri reports a leak otherwise.
    // SAFETY: There is only one test, and it is not creating or formatting a report
    unsafe { previous.expect("hooks were installed above").reclaim() };
    let report: Report<&str> = report!("leaf").context("parent");
    assert!(has_backtrace(&report));
}
