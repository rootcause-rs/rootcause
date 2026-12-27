//! Demonstrates how error sources are shown, and how to change it.
//!
//! In Rust's error system, errors can implement `Error::source()` to point to
//! their underlying cause, creating a chain. For example, a network error might
//! have an IO error as its source. Many errors only describe the outermost
//! problem in their own message, so rootcause shows the whole chain by default.
//!
//! If the chain is too noisy for some error type, then you can install a hook
//! to limit it or turn it off.

use rootcause::{
    ReportRef,
    handlers::{ContextFormattingStyle, FormattingFunction},
    hooks::{Hooks, context_formatter::ContextFormatterHook},
    markers::{Local, Uncloneable},
    prelude::*,
};

/// Simulates making an HTTP request that fails
async fn make_request(url: &str) -> Result<String, Report> {
    // This will fail with a DNS resolution error
    let response = reqwest::get(url).await?;
    let body = response.text().await?;
    Ok(body)
}

/// Context formatter that hides the sources of `reqwest::Error`
struct HideReqwestSources;

impl ContextFormatterHook<reqwest::Error> for HideReqwestSources {
    fn preferred_context_formatting_style(
        &self,
        _report: ReportRef<'_, reqwest::Error, Uncloneable, Local>,
        report_formatting_function: FormattingFunction,
    ) -> ContextFormattingStyle {
        ContextFormattingStyle {
            function: report_formatting_function,
            // Set this to `true` and use `follow_source_depth` to show only the
            // first few sources
            follow_source: false,
            follow_source_depth: None,
        }
    }
}

#[tokio::main]
async fn main() {
    let result = make_request("https://this-domain-definitely-does-not-exist-12345.com")
        .await
        .context("Failed to fetch user data");

    let Err(report) = result else {
        println!("The request unexpectedly succeeded");
        return;
    };

    println!("Default formatting:\n{report}\n");

    // Hooks apply when a report is formatted, so this also affects reports that
    // have already been created.
    Hooks::new()
        .context_formatter::<reqwest::Error, _>(HideReqwestSources)
        .install()
        .expect("Failed to install hooks");

    println!("With the sources hidden:\n{report}");
}
