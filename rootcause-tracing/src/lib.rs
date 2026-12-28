#![deny(
    missing_docs,
    elided_lifetimes_in_paths,
    unsafe_code,
    rustdoc::invalid_rust_codeblocks,
    rustdoc::broken_intra_doc_links,
    missing_copy_implementations,
    unused_doc_comments
)]
// Extra checks on nightly
#![cfg_attr(nightly_extra_checks, feature(rustdoc_missing_doc_code_examples))]
#![cfg_attr(nightly_extra_checks, deny(rustdoc::missing_doc_code_examples))]

//! Adds [`tracing`] spans to [`rootcause`] reports.
//!
//! The spans show what the program was doing when an error happened, and with
//! which values. This is especially useful in async code, where a backtrace
//! mostly contains functions of the runtime.
//!
//! # Adding the spans to every report
//!
//! This crate has two parts:
//!
//! - [`RootcauseLayer`] records the values of the fields of each span. It is
//!   always needed.
//! - [`SpanCollector`] is a hook that adds the current spans to every report.
//!   You can also [add them to single
//!   reports](#adding-the-spans-to-a-single-report) instead.
//!
//! ```
//! use rootcause::{hooks::Hooks, prelude::*};
//! use rootcause_tracing::{RootcauseLayer, SpanCollector};
//! use tracing_subscriber::layer::SubscriberExt;
//!
//! #[tracing::instrument]
//! fn charge(amount: u32) -> Result<(), Report> {
//!     Err(report!("The card was declined"))
//! }
//!
//! #[tracing::instrument]
//! fn checkout(user_id: u32) -> Result<(), Report> {
//!     charge(30).context("Failed to place the order")?;
//!     Ok(())
//! }
//!
//! fn main() {
//!     let subscriber = tracing_subscriber::fmt().finish().with(RootcauseLayer);
//!     tracing::subscriber::set_global_default(subscriber).expect("a subscriber is already set");
//!
//!     Hooks::new()
//!         .report_creation_hook(SpanCollector::new())
//!         .install()
//!         .expect("hooks are already installed");
//!
//!     if let Err(report) = checkout(42) {
//!         eprintln!("{report}");
//! #         let output = report.to_string();
//! #         assert!(output.contains("charge{amount=30}"));
//! #         assert_eq!(output.matches("checkout{user_id=42}").count(), 2);
//!     }
//! }
//! ```
//!
//! This prints:
//!
//! ```text
//!  ● Failed to place the order
//!  ├ src/main.rs:12
//!  ├ Tracing spans:
//!  │ │ checkout{user_id=42}
//!  │ ╰─
//!  │
//!  ● The card was declined
//!  ├ src/main.rs:7
//!  ╰ Tracing spans:
//!    │ charge{amount=30}
//!    │ checkout{user_id=42}
//!    ╰─
//! ```
//!
//! The innermost span comes first.
//!
//! # Adding the layer to your subscriber
//!
//! If you build your subscriber from layers, add [`RootcauseLayer`] as another
//! one. If you use `tracing_subscriber::fmt::init()`, replace it with this,
//! which still reads `RUST_LOG`, and still shows the messages of the `log`
//! crate. It needs the `env-filter` feature of `tracing-subscriber`:
//!
//! ```
//! use rootcause_tracing::RootcauseLayer;
//! use tracing_subscriber::{
//!     EnvFilter, Layer, filter::LevelFilter, layer::SubscriberExt, util::SubscriberInitExt,
//! };
//!
//! let filter = EnvFilter::builder()
//!     .with_default_directive(LevelFilter::INFO.into())
//!     .from_env_lossy();
//! tracing_subscriber::registry()
//!     .with(tracing_subscriber::fmt::layer().with_filter(filter))
//!     .with(RootcauseLayer)
//!     .init();
//! ```
//!
//! If `RUST_LOG` is not set, this shows messages up to the level `INFO`.
//!
//! In this example, the filter only applies to the log output. If you add a
//! filter to the whole subscriber, or use `tracing_subscriber::fmt()`, the
//! spans that it disables are also missing from the reports.
//!
//! # Missing spans or values
//!
//! A report only contains the spans that were entered when it was created. Use
//! `#[tracing::instrument]`, or enter the span yourself. The subscriber must also
//! not disable the span: by default, `tracing_subscriber::fmt()` disables spans
//! below the level `INFO`.
//!
//! The subscriber has to be based on [`Registry`], as in both of the examples
//! above. If the layer is missing, the report shows the names of the spans, and
//! the message "Span values missing. Was the RootcauseLayer installed
//! correctly?" instead of the values.
//!
//! # How long spans stay open
//!
//! A report keeps its spans open until it is dropped. Layers that measure or
//! export spans then see them end later. If you store reports for a long time,
//! use [`rootcause-preformat`] to replace the spans with text.
//!
//! [`rootcause-preformat`]: https://docs.rs/rootcause-preformat
//!
//! # Adding the spans to a single report
//!
//! Call [`attach_span`](SpanExt::attach_span) inside the span. If you call it
//! on the `Result` of an instrumented function, the span of that function has
//! already ended, and is not included:
//!
//! ```
//! # use tracing_subscriber::layer::SubscriberExt;
//! # tracing::subscriber::set_global_default(
//! #     tracing_subscriber::Registry::default().with(rootcause_tracing::RootcauseLayer),
//! # ).unwrap();
//! use rootcause::prelude::*;
//! use rootcause_tracing::SpanExt;
//!
//! #[tracing::instrument]
//! fn charge(amount: u32) -> Result<(), Report> {
//!     Err(report!("The card was declined").attach_span())
//! }
//! # assert!(charge(30).unwrap_err().to_string().contains("charge{amount=30}"));
//! ```
//!
//! # Environment variables
//!
//! If `ROOTCAUSE_TRACING=leafs` is set, [`SpanCollector::new`] only adds the
//! spans to reports without children. The variable is read once, when the first
//! collector is created. To choose this in code, change
//! [`capture_span_for_reports_with_children`](SpanCollector::capture_span_for_reports_with_children).

use std::{fmt, sync::OnceLock};

use rootcause::{
    Report, ReportMut,
    handlers::{
        AttachmentFormattingPlacement, AttachmentFormattingStyle, AttachmentHandler,
        FormattingFunction,
    },
    hooks::report_creation::ReportCreationHook,
    markers::{self, Dynamic, ObjectMarkerFor},
    report_attachment::ReportAttachment,
};
use tracing::{
    Span,
    field::{Field, Visit},
};
use tracing_subscriber::{
    Registry,
    registry::{LookupSpan, SpanRef},
};

/// The handler for [`Span`] attachments.
///
/// It shows the span and all of its parents. The values are read when the
/// report is formatted, so they include values that were recorded after the
/// error happened.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Copy, Clone)]
pub struct SpanHandler;

/// Captured field names and formatted values for a span.
#[derive(Default)]
struct CapturedFields(Vec<(&'static str, String)>);

impl CapturedFields {
    fn set(&mut self, name: &'static str, value: String) {
        match self.0.iter_mut().find(|(other, _)| *other == name) {
            Some((_, old_value)) => *old_value = value,
            None => self.0.push((name, value)),
        }
    }
}

impl Visit for CapturedFields {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.set(field.name(), format!("{value:?}"));
    }
}

impl AttachmentHandler<Span> for SpanHandler {
    fn display(value: &Span, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match value
            .with_subscriber(|(span_id, dispatch)| display_span_chain(span_id, dispatch, formatter))
        {
            Some(Ok(())) => Ok(()),
            Some(Err(e)) => Err(e),
            None => write!(formatter, "No tracing subscriber available"),
        }
    }

    fn debug(value: &Span, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        std::fmt::Debug::fmt(value, formatter)
    }

    fn preferred_formatting_style(
        span: &Span,
        _report_formatting_function: FormattingFunction,
    ) -> AttachmentFormattingStyle {
        AttachmentFormattingStyle::new(FormattingFunction::Display)
            .with_placement(if span.is_none() {
                AttachmentFormattingPlacement::Hidden
            } else {
                AttachmentFormattingPlacement::InlineWithHeader {
                    header: "Tracing spans:",
                }
            })
            .with_priority(9) // Slightly lower priority than backtraces (10)
    }
}

fn display_span_chain(
    span_id: &tracing::span::Id,
    dispatch: &tracing::Dispatch,
    formatter: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    let Some(registry) = dispatch.downcast_ref::<Registry>() else {
        write!(formatter, "No tracing registry subscriber found")?;
        return Ok(());
    };

    let Some(span) = registry.span(span_id) else {
        write!(formatter, "No span found for ID")?;
        return Ok(());
    };

    let mut first_span = true;

    for ancestor_span in span.scope() {
        if first_span {
            first_span = false;
        } else {
            writeln!(formatter)?;
        }
        display_span(ancestor_span, formatter)?;
    }

    Ok(())
}

fn display_span(
    span: SpanRef<'_, Registry>,
    formatter: &mut fmt::Formatter<'_>,
) -> Result<(), fmt::Error> {
    write!(formatter, "{}", span.name())?;

    let extensions = span.extensions();
    let Some(captured_fields) = extensions.get::<CapturedFields>() else {
        write!(
            formatter,
            "{{ Span values missing. Was the RootcauseLayer installed correctly? }}"
        )?;
        return Ok(());
    };

    if captured_fields.0.is_empty() {
        return Ok(());
    }

    write!(formatter, "{{")?;
    for (index, (name, value)) in captured_fields.0.iter().enumerate() {
        if index != 0 {
            write!(formatter, " ")?;
        }
        write!(formatter, "{name}={value}")?;
    }
    write!(formatter, "}}")
}

/// A layer that records the values of the fields of each span.
///
/// It does not affect other layers. See the [crate
/// documentation](self#adding-the-layer-to-your-subscriber) for how to add it.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Copy, Clone, Debug, Default)]
pub struct RootcauseLayer;

impl<S> tracing_subscriber::Layer<S> for RootcauseLayer
where
    S: tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
{
    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        id: &tracing::span::Id,
        ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let mut fields = CapturedFields::default();
        attrs.record(&mut fields);

        let span = ctx.span(id).expect("span not found");
        // This is not `insert`, because that panics if the subscriber has more
        // than one `RootcauseLayer`
        span.extensions_mut().replace(fields);
    }

    fn on_record(
        &self,
        id: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let mut new_fields = CapturedFields::default();
        values.record(&mut new_fields);

        let span = ctx.span(id).expect("span not found");
        let mut extensions = span.extensions_mut();
        if let Some(fields) = extensions.get_mut::<CapturedFields>() {
            for (name, value) in new_fields.0 {
                fields.set(name, value);
            }
        }
    }
}

/// A report creation hook that adds the current [`Span`] to each report.
///
/// It does nothing if there is no current span. See the [crate
/// documentation](self) for how to install it.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Copy, Clone)]
#[non_exhaustive]
pub struct SpanCollector {
    /// Whether to add the spans to reports that have children.
    ///
    /// If this is `false`, only the original error has the spans, and not the
    /// contexts that are added to it later.
    pub capture_span_for_reports_with_children: bool,
}

#[derive(Debug)]
struct RootcauseTracingEnvOptions {
    span_leafs_only: bool,
}

impl RootcauseTracingEnvOptions {
    fn get() -> &'static Self {
        static ROOTCAUSE_TRACING_FLAGS: OnceLock<RootcauseTracingEnvOptions> = OnceLock::new();

        ROOTCAUSE_TRACING_FLAGS.get_or_init(|| {
            let mut span_leafs_only = false;

            if let Some(var) = std::env::var_os("ROOTCAUSE_TRACING") {
                for v in var.to_string_lossy().split(',').map(str::trim) {
                    if v.eq_ignore_ascii_case("leafs") {
                        span_leafs_only = true;
                    }
                }
            }

            RootcauseTracingEnvOptions { span_leafs_only }
        })
    }
}

impl SpanCollector {
    /// Creates a collector that adds the spans to all reports.
    ///
    /// This can be changed with an [environment
    /// variable](self#environment-variables).
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    pub fn new() -> Self {
        let env_options = RootcauseTracingEnvOptions::get();
        let capture_span_for_reports_with_children = !env_options.span_leafs_only;

        Self {
            capture_span_for_reports_with_children,
        }
    }
}

impl Default for SpanCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl ReportCreationHook for SpanCollector {
    fn on_local_creation(&self, mut report: ReportMut<'_, Dynamic, markers::Local>) {
        let do_capture =
            self.capture_span_for_reports_with_children || report.children().is_empty();
        if do_capture {
            let span = Span::current();
            if !span.is_none() {
                let attachment = ReportAttachment::new_custom::<SpanHandler>(span);
                report.attachments_mut().push(attachment.into_dynamic());
            }
        }
    }

    fn on_sendsync_creation(&self, mut report: ReportMut<'_, Dynamic, markers::SendSync>) {
        let do_capture =
            self.capture_span_for_reports_with_children || report.children().is_empty();
        if do_capture {
            let span = Span::current();
            if !span.is_none() {
                let attachment = ReportAttachment::new_custom::<SpanHandler>(span);
                report.attachments_mut().push(attachment.into_dynamic());
            }
        }
    }
}

/// Adds the current [`Span`] to a report, or to the report in a `Result`.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
pub trait SpanExt: Sized {
    /// Attaches the current span, which includes its parents.
    ///
    /// It does nothing if there is no current span. See the [crate
    /// documentation](self#adding-the-spans-to-a-single-report) for an example,
    /// and for where to call this.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    fn attach_span(self) -> Self;
}

impl<C: ?Sized, T> SpanExt for Report<C, markers::Mutable, T>
where
    Span: ObjectMarkerFor<T>,
{
    fn attach_span(mut self) -> Self {
        let span = Span::current();
        if !span.is_disabled() {
            self = self.attach_custom::<SpanHandler, _>(span);
        }
        self
    }
}

impl<C: ?Sized, V, T> SpanExt for Result<V, Report<C, markers::Mutable, T>>
where
    Span: ObjectMarkerFor<T>,
{
    fn attach_span(self) -> Self {
        match self {
            Ok(v) => Ok(v),
            Err(report) => Err(report.attach_span()),
        }
    }
}

/// Compiles and runs the examples in the README.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
