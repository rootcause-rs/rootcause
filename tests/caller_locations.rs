//! Tests that every way of creating a report records the location of the caller,
//! and not a location inside rootcause.

// The locations recorded by `?` are part of what is being tested
#![allow(clippy::needless_question_mark)]

use std::fmt;

use rootcause::{
    IntoReport, IntoReportCollection, ReportConversion,
    compat::{IntoRootcause, MainReport},
    handlers,
    hooks::builtin_hooks::location::Location,
    markers::{Cloneable, Dynamic, Local, Mutable, ObjectMarkerFor, SendSync},
    option_ext::{NoneError, OptionExt},
    prelude::*,
    report_attachments::ReportAttachments,
    report_collection::ReportCollection,
};

#[derive(Debug)]
struct TestError;

impl fmt::Display for TestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "test error")
    }
}

impl std::error::Error for TestError {}

#[derive(Debug)]
struct App;

impl fmt::Display for App {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "app")
    }
}

impl<O, T> ReportConversion<TestError, O, T> for App
where
    App: ObjectMarkerFor<T>,
{
    fn convert_report(report: Report<TestError, O, T>) -> Report<Self, Mutable, T> {
        report.context(App)
    }
}

impl<O, T> ReportConversion<NoneError, O, T> for App
where
    App: ObjectMarkerFor<T>,
{
    fn convert_report(report: Report<NoneError, O, T>) -> Report<Self, Mutable, T> {
        report.context(App)
    }
}

type Debug = handlers::Debug;

fn err() -> Result<(), TestError> {
    Err(TestError)
}

fn none() -> Option<()> {
    None
}

/// Checks that all reports in the tree have exactly one location, which is the
/// line of the macro call
macro_rules! check {
    ($($report:expr;)*) => {$({
        let (report, line) = ($report, line!());
        for node in report.iter_reports() {
            let locations: Vec<String> = node
                .attachments()
                .iter()
                .filter_map(|attachment| attachment.downcast_inner::<Location>())
                .map(Location::to_string)
                .collect();
            let expected = format!("{}:{line}", file!());
            assert_eq!(locations, [expected], "{}", stringify!($report));
        }
    })*};
}

/// Returns the error from a function body, to test `?` and `bail!`
fn body<E>(f: impl FnOnce() -> Result<(), E>) -> E {
    f().unwrap_err()
}

#[rustfmt::skip]
#[test]
fn constructors() {
    check! { report!("message"); }
    check! { report!("message {}", 1); }
    check! { report!(TestError); }
    check! { body::<Report>(|| bail!("message")); }
    check! { body::<Report>(|| bail!(TestError)); }
    check! { Report::<TestError>::new(TestError); }
    check! { Report::new_sendsync(TestError); }
    check! { Report::new_local(TestError); }
    check! { Report::new_sendsync_custom::<Debug>(TestError); }
    check! { Report::new_local_custom::<Debug>(TestError); }
    check! { Report::<_, Mutable, SendSync>::from_parts::<Debug>(App, ReportCollection::new(), ReportAttachments::new()); }
}

#[rustfmt::skip]
#[test]
fn conversions() {
    check! { Report::<TestError>::from(TestError); }
    check! { Report::<Dynamic, Cloneable, Local>::from(TestError); }
    check! { Into::<Report>::into(TestError); }
    check! { body::<Report>(|| Ok(err()?)); }
    check! { IntoReport::<SendSync>::into_report(TestError); }
    check! { IntoReportCollection::<SendSync>::into_report_collection(TestError).context("context"); }
    check! { { let main: MainReport = body(|| Ok(err()?)); Report::<Dynamic, Cloneable, Local>::from(main) }; }
}

#[rustfmt::skip]
#[test]
fn report_methods() {
    check! { report!(TestError).context("context"); }
    check! { report!(TestError).context_custom::<Debug, _>("context"); }
    check! { report!(TestError).context_to::<App>(); }
    check! { report!(TestError).context_transform(|_| App); }
}

#[rustfmt::skip]
#[test]
fn result_ext() {
    check! { ResultExt::into_report(err()).unwrap_err(); }
    check! { err().context("context").unwrap_err(); }
    check! { err().context_with(|| "context").unwrap_err(); }
    check! { err().context_custom::<Debug, _>("context").unwrap_err(); }
    check! { err().context_custom_with::<Debug, _, _>(|| "context").unwrap_err(); }
    check! { err().context_to::<App>().unwrap_err(); }
    check! { err().context_transform(|_| App).unwrap_err(); }
    check! { err().attach("attachment").unwrap_err(); }
    check! { err().attach_with(|| "attachment").unwrap_err(); }
    check! { err().attach_custom::<Debug, _>("attachment").unwrap_err(); }
    check! { err().attach_custom_with::<Debug, _, _>(|| "attachment").unwrap_err(); }
    check! { err().local_into_report().unwrap_err(); }
    check! { err().local_context("context").unwrap_err(); }
    check! { err().local_context_with(|| "context").unwrap_err(); }
    check! { err().local_context_custom::<Debug, _>("context").unwrap_err(); }
    check! { err().local_context_custom_with::<Debug, _, _>(|| "context").unwrap_err(); }
    check! { err().local_context_to::<App>().unwrap_err(); }
    check! { err().local_context_transform(|_| App).unwrap_err(); }
    check! { err().local_attach("attachment").unwrap_err(); }
    check! { err().local_attach_with(|| "attachment").unwrap_err(); }
    check! { err().local_attach_custom::<Debug, _>("attachment").unwrap_err(); }
    check! { err().local_attach_custom_with::<Debug, _, _>(|| "attachment").unwrap_err(); }
}

#[rustfmt::skip]
#[test]
fn option_ext() {
    check! { none().ok_or_report().unwrap_err(); }
    check! { none().context("context").unwrap_err(); }
    check! { none().context_with(|| "context").unwrap_err(); }
    check! { none().context_custom::<Debug, _>("context").unwrap_err(); }
    check! { none().context_custom_with::<Debug, _, _>(|| "context").unwrap_err(); }
    check! { none().context_to::<App>().unwrap_err(); }
    check! { none().local_context("context").unwrap_err(); }
    check! { none().local_context_with(|| "context").unwrap_err(); }
    check! { none().local_context_custom::<Debug, _>("context").unwrap_err(); }
    check! { none().local_context_custom_with::<Debug, _, _>(|| "context").unwrap_err(); }
    check! { none().local_context_to::<App>().unwrap_err(); }
}

#[rustfmt::skip]
#[test]
fn iterator_ext() {
    let results = || [Ok(()), err(), Ok(()), err(), err()].into_iter();

    check! { results().collect_reports::<Vec<_>, SendSync>().unwrap_err().context("context"); }
    check! { results().collect_reports_vec::<SendSync>().unwrap_err().context("context"); }

    // All errors should be included, no matter where they are
    assert_eq!(results().collect_reports::<Vec<_>, SendSync>().unwrap_err().len(), 3);
    assert_eq!(results().collect_reports_vec::<SendSync>().unwrap_err().len(), 3);
}

#[rustfmt::skip]
#[test]
fn boxed_errors() {
    type SendSyncError = Box<dyn std::error::Error + Send + Sync>;
    type LocalError = Box<dyn std::error::Error>;

    check! { SendSyncError::from("message").into_rootcause(); }
    check! { LocalError::from("message").into_rootcause(); }
    check! { Err::<(), _>(SendSyncError::from("message")).into_rootcause().unwrap_err(); }
    check! { Err::<(), _>(LocalError::from("message")).into_rootcause().unwrap_err(); }
    check! { body::<Report>(|| Ok(Err(SendSyncError::from("message")).into_rootcause()?)); }
}

#[cfg(feature = "compat-anyhow1")]
#[rustfmt::skip]
#[test]
fn from_anyhow() {
    check! { anyhow::anyhow!("message").into_rootcause(); }
    check! { Err::<(), _>(anyhow::anyhow!("message")).into_rootcause().unwrap_err(); }
}

#[cfg(feature = "compat-eyre06")]
#[rustfmt::skip]
#[test]
fn eyre() {
    use rootcause::compat::eyre06::IntoEyre;

    check! { eyre::eyre!("message").into_rootcause(); }
    check! { Err::<(), _>(eyre::eyre!("message")).into_rootcause().unwrap_err(); }

    // The location recorded by eyre
    let check = |error: eyre::Report, line: u32| {
        let output = format!("{error:?}");
        let location = output.split("Location:").last().unwrap();
        // eyre also shows the column
        let expected = format!("{}:{line}:", file!());
        assert!(location.trim().starts_with(&expected), "{output}");
    };
    check(report!("message").into_eyre(), line!());
    check(Err::<(), Report>(report!("message")).into_eyre().unwrap_err(), line!());
    check(eyre::Report::from(report!("message")), line!());
    check(body(|| Ok(Err(report!("message"))?)), line!());
}

#[cfg(feature = "compat-error-stack08")]
#[rustfmt::skip]
#[test]
fn error_stack() {
    use error_stack08::Report as ErrorStack;
    use rootcause::compat::{ReportAsError, error_stack08::IntoErrorStack};

    check! { ErrorStack::new(TestError).into_rootcause(); }
    check! { Err::<(), _>(ErrorStack::new(TestError)).into_rootcause().unwrap_err(); }

    // The location recorded by error-stack
    let check = |error: ErrorStack<ReportAsError>, line: u32| {
        let location = error.downcast_ref::<std::panic::Location<'_>>().unwrap();
        assert_eq!((location.file(), location.line()), (file!(), line));
    };
    check(report!("message").into_error_stack(), line!());
    check(Err::<(), Report>(report!("message")).into_error_stack().unwrap_err(), line!());
    check(ErrorStack::from(report!("message")), line!());
    check(body(|| Ok(Err(report!("message"))?)), line!());
}
