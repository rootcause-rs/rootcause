//! Tests when hooks run, and which hook wins if there is more than one.
//!
//! Hooks are global, so everything is in a single test.

use std::{
    fmt,
    sync::atomic::{AtomicUsize, Ordering},
};

use rootcause::{
    ReportMut, ReportRef,
    hooks::{
        Hooks, builtin_hooks::report_formatter::DefaultReportFormatter,
        context_formatter::ContextFormatterHook, report_creation::ReportCreationHook,
    },
    markers::{Dynamic, Local, SendSync, Uncloneable},
    prelude::*,
};

static ONCE: AtomicUsize = AtomicUsize::new(0);
static LOCAL: AtomicUsize = AtomicUsize::new(0);
static SENDSYNC: AtomicUsize = AtomicUsize::new(0);

struct Count;

impl ReportCreationHook for Count {
    fn on_local_creation(&self, report: ReportMut<'_, Dynamic, Local>) {
        // The attachment of the collector that was added before this hook
        assert_eq!(report.attachments().len(), 1);
        LOCAL.fetch_add(1, Ordering::Relaxed);
    }

    fn on_sendsync_creation(&self, report: ReportMut<'_, Dynamic, SendSync>) {
        assert_eq!(report.attachments().len(), 1);
        SENDSYNC.fetch_add(1, Ordering::Relaxed);
        if report.children().is_empty() {
            ONCE.fetch_add(1, Ordering::Relaxed);
        }
    }
}

struct Prefix(&'static str);

impl ContextFormatterHook<&'static str> for Prefix {
    fn display(
        &self,
        report: ReportRef<'_, &'static str, Uncloneable, Local>,
        f: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        write!(f, "{}: {}", self.0, report.current_context())
    }
}

#[test]
fn hooks() {
    let before = report!("before");

    let installed = Hooks::new_without_locations()
        .attachment_collector(|| "collected")
        .report_creation_hook(Count)
        .context_formatter::<&'static str, _>(Prefix("first"))
        .context_formatter::<&'static str, _>(Prefix("second"))
        .report_formatter(DefaultReportFormatter::UNICODE)
        .report_formatter(DefaultReportFormatter::ASCII)
        .install();
    assert!(installed.is_ok());

    // Formatting hooks also apply to older reports, and the last one wins
    assert!(before.to_string().contains("o  second: before"));

    // Every new report runs the creation hooks, but conversions and clones do not
    let report = report!("a")
        .attach("attached")
        .context("b")
        .into_cloneable();
    let _ = report.clone().into_local().into_dynamic();
    assert_eq!(SENDSYNC.load(Ordering::Relaxed), 2);
    assert_eq!(LOCAL.load(Ordering::Relaxed), 0);
    // Only the original error has no children
    assert_eq!(ONCE.load(Ordering::Relaxed), 1);

    let _ = Report::new_local_custom::<handlers::Display>("local");
    assert_eq!(SENDSYNC.load(Ordering::Relaxed), 2);
    assert_eq!(LOCAL.load(Ordering::Relaxed), 1);
}
