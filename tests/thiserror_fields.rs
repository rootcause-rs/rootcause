//! Tests that a report can be a field of an error type that uses `thiserror`.
//!
//! We do not recommend this pattern, but it is useful for migrations. It depends
//! on `thiserror` calling the method `as_dyn_error` without a path. `thiserror`
//! has a test for this, so that it keeps working in 2.x, see
//! <https://github.com/dtolnay/thiserror/pull/492>.

use std::error::Error;

use rootcause::{
    markers::{Dynamic, Local, Mutable},
    prelude::*,
};

#[derive(Debug, thiserror::Error)]
enum AppError {
    #[error("from")]
    From(#[from] Report),
    #[error("source")]
    Source { source: Report<std::fmt::Error> },
}

#[derive(Debug, thiserror::Error)]
#[error(transparent)]
struct Transparent(Report);

#[derive(Debug, thiserror::Error)]
enum OtherFields {
    #[error("optional")]
    Optional(#[source] Option<Report>),
    #[error("boxed")]
    Boxed(#[source] Box<Report>),
    #[error("local")]
    Local(#[from] Report<Dynamic, Mutable, Local>),
    #[error(transparent)]
    TransparentBoxed(Box<Report>),
    #[error(transparent)]
    TransparentLocal(Report<std::fmt::Error, Mutable, Local>),
}

// The type parameter must not add bounds to the fields that are reports.
#[derive(Debug, thiserror::Error)]
enum Generic<T> {
    #[error("value {0}")]
    Value(T),
    #[error("source")]
    Source(#[source] Report),
    #[error(transparent)]
    Transparent(Report),
}

fn failing() -> Result<(), Report> {
    Err(report!("inner").attach("attachment"))
}

fn convert() -> Result<(), AppError> {
    failing()?;
    Ok(())
}

#[test]
fn report_is_the_source() {
    let error: AppError = convert().unwrap_err();
    assert!(error.source().unwrap().to_string().contains("● inner"));
    let error = AppError::Source {
        source: report!(std::fmt::Error),
    };
    assert!(error.source().is_some());
    let error = Transparent(failing().unwrap_err());
    assert!(error.to_string().contains("● inner"));
}

#[track_caller]
fn assert_source_is_inner(error: &dyn Error) {
    assert!(error.source().unwrap().to_string().contains("● inner"));
}

#[test]
fn optional_report_is_the_source() {
    assert_source_is_inner(&OtherFields::Optional(Some(report!("inner"))));
    assert!(OtherFields::Optional(None).source().is_none());
}

#[test]
fn boxed_report_is_the_source() {
    assert_source_is_inner(&OtherFields::Boxed(Box::new(report!("inner"))));
    let error = OtherFields::TransparentBoxed(Box::new(report!("inner")));
    assert!(error.to_string().contains("● inner"));
    assert!(error.source().is_none());
}

#[test]
fn local_report_is_the_source() {
    let report: Report<Dynamic, Mutable, Local> = report!("inner").into_local();
    assert_source_is_inner(&OtherFields::from(report));
    let error = OtherFields::TransparentLocal(Report::new_local(std::fmt::Error));
    assert!(error.to_string().contains(&std::fmt::Error.to_string()));
    assert!(error.source().is_none());
}

#[test]
fn report_in_generic_error_is_the_source() {
    assert!(Generic::Value(1).source().is_none());
    assert_source_is_inner(&Generic::<u8>::Source(report!("inner")));
    let error = Generic::<u8>::Transparent(report!("inner"));
    assert!(error.to_string().contains("● inner"));
    assert!(error.source().is_none());
}

#[test]
fn nested_report_has_no_empty_first_line() {
    let report: Report<AppError> = report!(convert().unwrap_err());
    let output = report.to_string();
    let mut lines = output
        .lines()
        .skip_while(|line| !line.contains("Caused by:"));
    lines.next();
    let first: &str = lines.next().unwrap();
    assert!(first.ends_with("● inner"), "{output}");
    assert!(output.contains("attachment"));
}
