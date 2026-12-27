//! Tests for which span fields are shown.

use rootcause::prelude::*;
use rootcause_tracing::{RootcauseLayer, SpanExt};
use tracing::{field::Empty, info_span};
use tracing_subscriber::{Registry, layer::SubscriberExt};

fn report_in_span() -> String {
    let span = info_span!("request", id = 1, user = Empty, status = Empty);
    let _guard = span.enter();
    span.record("user", 42);
    span.record("status", "pending");
    span.record("status", "done");
    report!("failed").attach_span().to_string()
}

#[test]
fn late_fields_are_shown() {
    let subscriber = Registry::default().with(RootcauseLayer);
    let output = tracing::subscriber::with_default(subscriber, report_in_span);
    assert!(
        output.contains("request{id=1 user=42 status=\"done\"}"),
        "{output}"
    );
}

#[test]
fn installing_the_layer_twice_is_harmless() {
    let subscriber = Registry::default()
        .with(RootcauseLayer)
        .with(RootcauseLayer);
    let output = tracing::subscriber::with_default(subscriber, report_in_span);
    assert!(
        output.contains("request{id=1 user=42 status=\"done\"}"),
        "{output}"
    );
}
