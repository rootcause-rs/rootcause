//! Tests `RUST_BACKTRACE=0`.
//!
//! The environment variables are only read once, so this is a separate test
//! binary with a single test.

use rootcause::{hooks::Hooks, prelude::*};
use rootcause_backtrace::{Backtrace, BacktraceCollector, BacktraceExt};

fn has_backtrace<C: ?Sized>(report: &Report<C>) -> bool {
    report
        .attachments()
        .iter()
        .any(|attachment| attachment.downcast_inner::<Backtrace>().is_some())
}

#[test]
fn rust_backtrace_0_disables_the_collector() {
    // SAFETY: This is the only test in this binary, and no other threads access
    // the environment
    unsafe { std::env::set_var("RUST_BACKTRACE", "0") };

    let mut collector = BacktraceCollector::new_from_env();
    assert!(!collector.enabled);
    Hooks::new()
        .report_creation_hook(collector)
        .install()
        .expect("hooks are already installed");
    let report: Report = report!("without backtrace");
    assert!(!has_backtrace(&report));

    // An explicit request still captures a backtrace
    assert!(has_backtrace(&report.attach_backtrace()));

    // The setting can be overridden
    collector.enabled = true;
    let previous = Hooks::new().report_creation_hook(collector).replace();
    // Free the previous hooks, because Miri reports a leak otherwise.
    // SAFETY: There is only one test, and it is not creating or formatting a report
    unsafe { previous.expect("hooks were installed above").reclaim() };
    let report: Report = report!("with backtrace");
    assert!(has_backtrace(&report));
}
