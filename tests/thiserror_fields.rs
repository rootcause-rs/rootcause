//! Tests that a report can be a field of an error type that uses `thiserror`.
//!
//! We do not recommend this pattern, but it is useful for migrations. It depends
//! on `thiserror` calling the method `as_dyn_error` without a path, see
//! <https://github.com/dtolnay/thiserror/issues/452>. If a new version of
//! `thiserror` changes that, this test fails to compile.

use std::error::Error;

use rootcause::prelude::*;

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
