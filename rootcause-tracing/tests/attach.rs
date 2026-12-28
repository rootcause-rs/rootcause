//! Tests which spans are attached to a report.

use rootcause::{markers::Local, prelude::*};
use rootcause_tracing::{RootcauseLayer, SpanExt};
use tracing::Span;
use tracing_subscriber::{Registry, layer::SubscriberExt};

fn spans<C: ?Sized, T>(report: &Report<C, rootcause::markers::Mutable, T>) -> usize {
    report
        .attachments()
        .iter()
        .filter(|attachment| attachment.downcast_inner::<Span>().is_some())
        .count()
}

#[tracing::instrument]
fn inside(id: u32) -> Result<(), Report> {
    Err(report!("inside").attach_span())
}

#[tracing::instrument]
fn returned(id: u32) -> Result<(), Report> {
    Err(report!("returned"))
}

#[tracing::instrument]
fn caller() -> Report {
    returned(1).attach_span().unwrap_err()
}

#[test]
fn attached_spans() {
    let subscriber = Registry::default().with(RootcauseLayer);
    tracing::subscriber::with_default(subscriber, || {
        let report: Report = inside(1).unwrap_err();
        assert_eq!(spans(&report), 1);
        assert!(report.to_string().contains("inside{id=1}"));

        // The span of `returned` has already ended
        let report: Report = returned(1).attach_span().unwrap_err();
        assert_eq!(spans(&report), 0);
        let report: Report = caller();
        assert!(report.to_string().contains("caller"));
        assert!(!report.to_string().contains("returned{id=1}"));

        let _span = tracing::info_span!("local").entered();
        let report: Report<&str, _, Local> =
            Report::new_local_custom::<handlers::Display>("local").attach_span();
        assert_eq!(spans(&report), 1);
        assert!(Ok::<u32, Report>(1).attach_span().is_ok());
    });
}

#[test]
fn missing_layer() {
    tracing::subscriber::with_default(Registry::default(), || {
        let output = inside(1).unwrap_err().to_string();
        assert!(output.contains("Was the RootcauseLayer installed correctly?"));
    });
}
