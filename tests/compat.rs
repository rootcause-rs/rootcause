//! Tests for what the conversions to and from other libraries keep.

use std::{error::Error, io, rc::Rc};

use rootcause::{
    compat::{IntoRootcause, MainReport, ReportAsError, boxed_error::IntoBoxedError},
    markers::{Dynamic, Local, Mutable},
    prelude::*,
};

fn io_error() -> io::Error {
    io::Error::from(io::ErrorKind::NotFound)
}

fn report() -> Report {
    report!(io_error())
        .attach("attachment")
        .context("context")
        .into_dynamic()
}

/// An error with a source.
#[derive(Debug, thiserror::Error)]
#[error("outer")]
struct Outer(#[source] io::Error);

/// Checks that a report still has its structure.
fn check(report: &Report<Dynamic, rootcause::markers::Cloneable>) {
    assert_eq!(report.children().len(), 1);
    assert_eq!(report.iter_downcast_context::<io::Error>().count(), 1);
}

// The context is the box itself, so this is the type to search for
#[allow(clippy::borrowed_box)]
#[test]
fn boxed_error() {
    let boxed: Box<dyn Error + Send + Sync> = report().into_boxed_error();
    let output = boxed.to_string();
    assert!(output.contains("● context") && output.contains("attachment"));
    assert!(boxed.source().is_none());
    assert!(!boxed.is::<io::Error>());
    check(&boxed.downcast::<ReportAsError>().unwrap().0);

    let boxed: Box<dyn Error + Send + Sync> = report().into();
    assert!(boxed.is::<ReportAsError>());
    let result: Result<(), Box<dyn Error + Send + Sync>> = Err(report()).into_boxed_error();
    assert!(result.unwrap_err().is::<ReportAsError>());
    let result: Result<u32, Report> = Ok(42);
    assert_eq!(result.into_boxed_error().unwrap(), 42);

    let local = || Report::new_local_custom::<handlers::Display>(Rc::<str>::from("rc"));
    let boxed: Box<dyn Error> = local().into_boxed_error();
    assert!(boxed.to_string().contains("● rc"));
    let boxed: Box<dyn Error> = local().into();
    assert!(boxed.is::<ReportAsError<Dynamic, Local>>());
    let result: Result<(), Box<dyn Error>> = Err(local()).into_boxed_error();
    let error = result.unwrap_err();
    assert!(error.is::<ReportAsError<Dynamic, Local>>());
    let result: Result<u32, Report<Dynamic, Mutable, Local>> = Ok(42);
    assert_eq!(result.into_boxed_error().unwrap(), 42);

    let boxed: Box<dyn Error + Send + Sync> = Box::new(io_error());
    let report: Report = boxed.into_rootcause();
    assert!(report.children().is_empty());
    let context: &Box<dyn Error + Send + Sync> = report.downcast_current_context().unwrap();
    assert!(context.is::<io::Error>());

    let boxed: Box<dyn Error> = Box::new(io_error());
    let report: Report<Dynamic, Mutable, Local> = boxed.into_rootcause();
    let context: &Box<dyn Error> = report.downcast_current_context().unwrap();
    assert!(context.is::<io::Error>());
    let output = format!("{report} {report:?}");
    assert!(output.contains("● entity not found") && output.contains("● Kind(NotFound)"));

    let result: Result<u32, Box<dyn Error + Send + Sync>> = Ok(42);
    assert_eq!(result.into_rootcause().unwrap(), 42);

    // Both types are formatted in the same way, and show the source
    let boxed: Box<dyn Error> = Box::new(Outer(io_error()));
    let local = boxed.into_rootcause();
    let boxed: Box<dyn Error + Send + Sync> = Box::new(Outer(io_error()));
    let send_sync = boxed.into_rootcause();
    for output in [local.to_string(), send_sync.to_string()] {
        assert!(output.contains("● outer\n") && output.contains("entity not found"));
    }
    // The source is shown, although it is already a part of the debug output
    for output in [format!("{local:?}"), format!("{send_sync:?}")] {
        assert!(output.contains("● Outer(Kind(NotFound))"));
    }
}

#[cfg(feature = "compat-anyhow1")]
#[test]
fn anyhow1() {
    use rootcause::compat::anyhow1::IntoAnyhow;

    let error: anyhow::Error = report().into_anyhow();
    let output = error.to_string();
    assert!(output.contains("● context") && output.contains("attachment"));
    assert_eq!(error.chain().count(), 1);
    assert!(!error.is::<io::Error>());
    check(&error.downcast::<ReportAsError>().unwrap().0);
    let error: anyhow::Error = report().into();
    assert!(error.is::<ReportAsError>());
    let result: anyhow::Result<()> = Err(report()).into_anyhow();
    assert!(result.unwrap_err().is::<ReportAsError>());
    let result: Result<u32, Report> = Ok(42);
    assert_eq!(result.into_anyhow().unwrap(), 42);

    let error = anyhow::Error::new(io_error()).context("anyhow context");
    let report: Report = error.into_rootcause();
    assert!(report.children().is_empty());
    assert_eq!(report.iter_downcast_context::<io::Error>().count(), 0);
    let error: &anyhow::Error = report.downcast_current_context().unwrap();
    assert!(error.is::<io::Error>());
    // Only the debug output of anyhow contains the source, so it is added for `{}`
    for output in [report.to_string(), format!("{report:?}")] {
        assert!(output.contains("● anyhow context\n"));
        assert_eq!(output.matches("Caused by:").count(), 1);
    }
    assert!(report.to_string().contains("╰ entity not found"));
}

#[cfg(feature = "compat-eyre06")]
#[test]
fn eyre06() {
    use rootcause::compat::eyre06::IntoEyre;

    let error: eyre::Report = report().into_eyre();
    let output = error.to_string();
    assert!(output.contains("● context") && output.contains("attachment"));
    assert_eq!(error.chain().count(), 1);
    check(&error.downcast::<ReportAsError>().unwrap().0);
    let error: eyre::Report = report().into();
    assert!(error.is::<ReportAsError>());
    let result: eyre::Result<()> = Err(report()).into_eyre();
    assert!(result.unwrap_err().is::<ReportAsError>());
    let result: Result<u32, Report> = Ok(42);
    assert_eq!(result.into_eyre().unwrap(), 42);

    let error = eyre::Report::new(io_error()).wrap_err("eyre context");
    let report: Report = error.into_rootcause();
    assert!(report.children().is_empty());
    let error: &eyre::Report = report.downcast_current_context().unwrap();
    assert!(error.is::<io::Error>());
    // Only the debug output of eyre contains the source, so it is added for `{}`
    for output in [report.to_string(), format!("{report:?}")] {
        assert!(output.contains("● eyre context\n"));
        assert_eq!(output.matches("Caused by:").count(), 1);
    }
    assert!(report.to_string().contains("╰ entity not found"));
    assert!(!report.to_string().contains("Location:"));
}

#[cfg(feature = "compat-error-stack08")]
#[test]
fn error_stack08() {
    use error_stack08::Report as ErrorStack;
    use rootcause::compat::error_stack08::IntoErrorStack;

    let error: ErrorStack<ReportAsError> = report().into_error_stack();
    check(&error.current_context().0);
    // The context type is kept
    let typed: Report<io::Error> = report!(io_error());
    let error: ErrorStack<ReportAsError<io::Error>> = typed.into();
    let kind = error.current_context().0.current_context().kind();
    assert_eq!(kind, io::ErrorKind::NotFound);
    let result: Result<(), ErrorStack<ReportAsError>> = Err(report()).into_error_stack();
    check(&result.unwrap_err().current_context().0);
    let result: Result<u32, Report> = Ok(42);
    assert_eq!(result.into_error_stack().unwrap(), 42);

    let error = ErrorStack::new(io_error()).attach("attachment");
    let report: Report<ErrorStack<io::Error>> = error.into_rootcause();
    assert!(report.children().is_empty());
    let kind = report.current_context().current_context().kind();
    assert_eq!(kind, io::ErrorKind::NotFound);
    // Only the debug output of error-stack contains the attachments
    assert!(!report.to_string().contains("attachment"));
    assert!(format!("{report:?}").contains("attachment"));
}

#[test]
fn main_report() {
    let report: MainReport = report().into();
    assert!(format!("{:?}", report.clone()).contains("● context"));
    assert!(format!("{:?}", self::report()).contains("● \"context\""));
    let _: MainReport = io_error().into();
}

#[test]
fn report_as_error() {
    let error: ReportAsError = report().into();
    check(&error.0);
    assert!(error.source().is_none());
    assert_eq!(error.clone().0.strong_count(), 2);
    let from_ref: ReportAsError = error.0.as_ref().into();
    assert_eq!(from_ref.0.strong_count(), 2);
    assert_eq!(
        format!("{error} {error:?}"),
        format!("{} {:?}", error.0, error.0)
    );
}
