//! Tests that reports can be used in functions that return a boxed error.

use std::{error::Error, io, rc::Rc};

use rootcause::{compat::ReportAsError, markers::Local, prelude::*};

fn io_error() -> io::Error {
    io::Error::from(io::ErrorKind::NotFound)
}

/// Defines functions that return the given error type, and use a report in
/// different ways.
macro_rules! functions {
    ($module:ident, $error:ty) => {
        mod $module {
            use super::*;

            pub fn question_mark() -> Result<(), $error> {
                fn inner() -> Result<(), Report> {
                    Err(report!("message"))
                }
                inner()?;
                Ok(())
            }

            pub fn context() -> Result<(), $error> {
                Err(io_error()).context("message")?;
                Ok(())
            }

            pub fn bail() -> Result<(), $error> {
                bail!("message")
            }

            pub fn bail_with_error() -> Result<(), $error> {
                bail!(io_error())
            }
        }
    };
}

functions!(plain, Box<dyn Error>);
functions!(send_sync, Box<dyn Error + Send + Sync>);

#[test]
fn send_sync_report_to_plain_box() {
    for function in [plain::question_mark, plain::context, plain::bail] {
        let error: Box<dyn Error> = function().unwrap_err();
        assert!(error.is::<ReportAsError>());
        assert!(error.to_string().contains("● message"));
    }
    assert!(plain::bail_with_error().unwrap_err().is::<ReportAsError>());
}

#[test]
fn send_sync_report_to_send_sync_box() {
    for function in [
        send_sync::question_mark,
        send_sync::context,
        send_sync::bail,
    ] {
        let error: Box<dyn Error + Send + Sync> = function().unwrap_err();
        assert!(error.is::<ReportAsError>());
        assert!(error.to_string().contains("● message"));
    }
    assert!(
        send_sync::bail_with_error()
            .unwrap_err()
            .is::<ReportAsError>()
    );
}

#[test]
fn local_report_to_plain_box() {
    fn local() -> Result<(), Box<dyn Error>> {
        let report: Report<Rc<str>, _, Local> =
            Report::new_local_custom::<handlers::Display>(Rc::from("message"));
        Err(report)?
    }
    assert!(local().unwrap_err().to_string().contains("● message"));
}
