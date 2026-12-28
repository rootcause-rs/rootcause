//! Tests the contents of captured backtraces.
//!
//! These are not doctests, because doctests are built without the debug
//! information that a backtrace needs.

use rootcause::{markers::Local, prelude::*};
use rootcause_backtrace::{Backtrace, BacktraceEntry, BacktraceExt, BacktraceFilter};

fn functions<C: ?Sized, O, T>(report: &Report<C, O, T>) -> Vec<&str>
where
    O: rootcause::markers::ReportOwnershipMarker,
{
    let attachments = report.attachments();
    let mut backtraces = attachments
        .iter()
        .filter_map(|attachment| attachment.downcast_inner::<Backtrace>());
    let backtrace = backtraces.next().expect("there should be a backtrace");
    backtrace
        .entries
        .iter()
        .filter_map(|entry| match entry {
            BacktraceEntry::Frame(frame) => Some(frame.sym_demangled.as_str()),
            _ => None,
        })
        .collect()
}

fn contains(functions: &[&str], name: &str) -> bool {
    functions.iter().any(|function| function.contains(name))
}

#[inline(never)]
fn attached_inside() -> Result<(), Report> {
    Err(report!("inside").attach_backtrace())
}

#[inline(never)]
fn attached_after_return() -> Result<(), Report> {
    Err(report!("after return"))
}

#[test]
fn captures_where_the_method_is_called() {
    let report: Report = attached_inside().unwrap_err();
    assert!(contains(&functions(&report), "attached_inside"));
    assert!(report.to_string().contains("attached_inside"));

    // The calls inside the function are not included after it has returned
    let report: Report = attached_after_return().attach_backtrace().unwrap_err();
    let functions = functions(&report);
    assert!(!contains(&functions, "attached_after_return"));
    assert!(contains(&functions, "captures_where_the_method_is_called"));
}

#[test]
fn attaches_with_filter() {
    let mut filter = BacktraceFilter::DEFAULT;
    filter.max_entry_count = 1;
    let report: Report = report!("message").attach_backtrace_with_filter(&filter);
    assert_eq!(functions(&report).len(), 1);

    let mut filter = BacktraceFilter::DEFAULT;
    filter.show_full_path = true;
    let output = report!("message")
        .attach_backtrace_with_filter(&filter)
        .to_string();
    assert!(output.contains("capture.rs"), "{output}");
    assert!(!output.contains("[..]"), "{output}");

    let local: Report<_, _, Local> =
        Report::new_local_custom::<handlers::Display>("message").attach_backtrace();
    assert!(!functions(&local).is_empty());
    let result: Result<u32, Report> = Ok(1);
    assert_eq!(result.attach_backtrace_with_filter(&filter).unwrap(), 1);
}
