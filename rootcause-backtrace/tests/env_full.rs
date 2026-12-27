//! Tests that `attach_backtrace` respects the environment. This is a separate
//! file with a single test, since the environment is only read once.

use rootcause::prelude::*;
use rootcause_backtrace::BacktraceExt;

#[test]
fn attach_backtrace_respects_rust_backtrace_full() {
    // SAFETY: No other threads are accessing the environment
    unsafe { std::env::set_var("RUST_BACKTRACE", "full") };

    let output = report!("failed").attach_backtrace().to_string();
    assert!(output.contains("Backtrace"), "{output}");
    assert!(!output.contains("omitted"), "{output}");
}
