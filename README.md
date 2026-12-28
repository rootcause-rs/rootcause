# rootcause

An error reporting library with structured, inspectable error reports.

[![Build Status](https://github.com/rootcause-rs/rootcause/actions/workflows/rust.yml/badge.svg?branch=main)](https://github.com/rootcause-rs/rootcause/actions/workflows/rust.yml)
[![Crates.io](https://img.shields.io/crates/v/rootcause.svg)](https://crates.io/crates/rootcause)
[![Documentation](https://docs.rs/rootcause/badge.svg)](https://docs.rs/rootcause)
[![Discord](https://img.shields.io/discord/1430547172159651860.svg?label=&logo=discord&logoColor=ffffff&color=7389D8&labelColor=6A7EC2)](https://discord.gg/Hs6ezQ6Y4U)
[![License: MIT/Apache-2.0](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](https://github.com/rootcause-rs/rootcause#license)

<img src="https://github.com/rootcause-rs/rootcause/raw/main/rootcause.png" width="192">

## Overview

rootcause provides the [`Report`] type, which you use as the error type of your functions: `Result<T, Report>`. The `?` operator converts most other errors to reports. As a report is returned through your code, you can add to it:

- Context, which describes what went wrong at a higher level, such as "Failed to read the user list".
- Attachments, which are details such as a file path or a request ID.

Both can be values of your own types, not only strings. You can print the report as a readable message, or handle the error in code, where the values still have their original types.

For example, the error "No such file or directory" does not say which file is missing, or what the program needed it for. `count_users` adds both, and its caller adds another context:

```rust
use std::fs;

use rootcause::prelude::*;

fn count_users(path: &str) -> Result<usize, Report> {
    let users: String = fs::read_to_string(path)
        .attach_with(|| format!("path: {path}"))
        .context("Failed to read the user list")?;
    Ok(users.lines().count())
}

fn print_statistics() -> Result<(), Report> {
    let count: usize = count_users("users.txt").context("Failed to create the statistics")?;
    println!("{count} users");
    Ok(())
}

fn main() {
    if let Err(report) = print_statistics() {
        eprintln!("{report}");
    }
}
```

This prints:

```text
 ● Failed to create the statistics
 ├ src/main.rs:13
 │
 ● Failed to read the user list
 ├ src/main.rs:8
 │
 ● No such file or directory (os error 2)
 ├ src/main.rs:7
 ╰ path: users.txt
```

The original error is at the bottom. Each call to `context` added a step above it, and `attach_with` added the path. `attach_with` only runs its closure if there is an error. Use `attach` if you already have the value. By default, a report also contains the source location where each step was created.

## Getting started

Add rootcause to your project:

```sh
cargo add rootcause
```

Then use `Report` as the error type of a function, and add context and attachments where they are useful.

- The `?` operator works for all errors that implement `Error + Send + Sync`. If a function only uses `?` on such errors, you only have to change its return type. For `Box<dyn Error + Send + Sync>`, call [`into_rootcause()`](https://docs.rs/rootcause/latest/rootcause/compat/) first. This also works for the errors of libraries such as anyhow, if you enable the matching `compat-*` feature.
- `report!` and `bail!` create a report from a message or from your own error type.
- To return a report from `main`, use [`MainReport`](https://docs.rs/rootcause/latest/rootcause/compat/struct.MainReport.html), which prints it as in the example above.
- The crate is `no_std`, but requires `alloc`.

To learn more:

- [`examples/basic.rs`](examples/basic.rs) is a longer introduction.
- The [documentation](https://docs.rs/rootcause) explains the concepts, and has a list of where to find things.
- The [examples directory](examples/README.md) has programs for many use cases.

## Why rootcause?

### Report several failures at once

Most reports are a simple chain, as in the example above. If several operations fail, a report can also contain all of the failures. This is useful for retries and parallel tasks, and when you validate input, because the user gets all of the errors at once:

```rust
use rootcause::prelude::*;

fn parse_measurements(text: &str) -> Result<Vec<f64>, Report> {
    let measurements: Vec<f64> = text
        .lines()
        .map(|line| line.parse::<f64>().attach_with(|| format!("line: {line:?}")))
        .collect_reports()
        .context("Invalid measurements")?;
    Ok(measurements)
}

fn main() {
    if let Err(report) = parse_measurements("20.5\n21,0\n19.8\n\n") {
        eprintln!("{report}");
    }
}
```

```text
 ● Invalid measurements
 ├ src/main.rs:8
 │
 ├─ ● invalid float literal
 │  ├ src/main.rs:6
 │  ╰ line: "21,0"
 │
 ╰─ ● cannot parse float from empty string
    ├ src/main.rs:6
    ╰ line: ""
```

You can also add failures one at a time, for example to keep the error of each retry. See [`retry_with_collection.rs`](examples/retry_with_collection.rs) and [`batch_processing.rs`](examples/batch_processing.rs).

### Use the values in a report

Contexts and attachments keep their original types, and each attachment belongs to one context. If several requests failed, this function finds the one that was rate limited, and returns its delay:

```rust
use std::time::Duration;

use rootcause::{prelude::*, report_collection::ReportCollection};

#[derive(Debug, thiserror::Error)]
#[error("HTTP status {0}")]
struct HttpStatus(u16);

#[derive(Debug, derive_more::Display)]
#[display("retry after {} s", _0.as_secs())]
struct RetryAfter(Duration);

fn retry_delay(report: &Report) -> Option<Duration> {
    report
        .iter_reports()
        .filter(|node| matches!(node.downcast_current_context(), Some(HttpStatus(429))))
        .flat_map(|node| node.attachments())
        .find_map(|attachment| attachment.downcast_inner::<RetryAfter>())
        .map(|retry_after| retry_after.0)
}

fn main() {
    let unavailable = report!(HttpStatus(503)).attach(RetryAfter(Duration::from_secs(600)));
    let rate_limited = report!(HttpStatus(429)).attach(RetryAfter(Duration::from_secs(30)));
    let report: Report = [unavailable, rate_limited]
        .into_iter()
        .collect::<ReportCollection>()
        .context("Failed to send the messages")
        .into_dynamic();
    assert_eq!(retry_delay(&report), Some(Duration::from_secs(30)));
}
```

See [`inspecting_errors.rs`](examples/inspecting_errors.rs) for a longer example.

### Let callers handle specific errors

A plain `Report` accepts any error. This is enough if callers only print the error or pass it on. If they need to handle specific errors, which is common for libraries, use `Report<MyError>`:

```rust
use rootcause::prelude::*;

#[derive(Debug, thiserror::Error)]
enum InsertError {
    #[error("The database did not respond in time")]
    Timeout,
    #[error("The email address is already in use")]
    DuplicateEmail,
}

fn insert_user(email: &str) -> Result<(), Report<InsertError>> {
    // ...
    Err(report!(InsertError::DuplicateEmail).attach(format!("email: {email}")))
}

fn sign_up(email: &str) -> Result<&'static str, Report> {
    let Err(report) = insert_user(email) else {
        return Ok("Welcome!");
    };
    match report.current_context() {
        InsertError::DuplicateEmail => Ok("You already have an account"),
        InsertError::Timeout => Err(report.into_dynamic()),
    }
}
```

In a function that returns `Report<InsertError>`, `?` only accepts an `InsertError` or a `Report<InsertError>`. Add an `InsertError` as context to other errors first, such as `.context(InsertError::Timeout)?`.

See [`typed_reports.rs`](examples/typed_reports.rs) for a longer example.

### Clone a report

A new report can be modified, but not cloned. If you need it in several places, for example to log it in the background and also show it to the user, convert it to a cloneable report. A cloneable report can no longer be modified:

```rust
use std::thread;

use rootcause::{markers::Cloneable, prelude::*};

fn main() {
    let report: Report = report!("Failed to save the document");
    let report: Report<_, Cloneable> = report.into_cloneable();

    let for_log = report.clone();
    let logger = thread::spawn(move || eprintln!("{for_log}"));
    println!("{report}");
    logger.join().unwrap();
}
```

A report can also contain values that are not `Send + Sync`, such as an `Rc`. See [report type parameters](https://docs.rs/rootcause/latest/rootcause/#report-type-parameters).

### Change all reports in a program

[Hooks](https://docs.rs/rootcause/latest/rootcause/hooks/) apply to all reports in a program. A hook can add a request ID to every new report, hide sensitive values, or print reports with colors or in your own format. See [`report_creation_hook.rs`](examples/report_creation_hook.rs) and [`formatting_hooks.rs`](examples/formatting_hooks.rs).

To change how a single value is formatted, use a handler. See [`custom_handler.rs`](examples/custom_handler.rs).

## Design goals

- **Ergonomic**: The `?` operator should work with most error types, even ones not designed for this library.
- **Multi-failure tracking**: When several operations fail, such as retry attempts or the items of a batch, one report should be able to contain all of the failures.
- **Inspectable**: The objects in a report should not be glorified strings. It should be easy to inspect them and interact with them.
- **Optionally typed**: You should be able to choose whether the type of the error is part of the function signature.
- **Beautiful**: The default output should look pleasant.
- **Customizable**: If the default does not match your needs, you should be able to change which information is collected and how it is formatted.
- **Self-documenting**: Reports should automatically capture information that is useful for debugging, such as source locations.
- **Cloneable**: It should be possible to clone a report when you need to.
- **Lightweight**: A `Report` should have the size of a pointer, to keep `Result<T, Report>` small and fast.

## Companion crates

These features are in separate crates, to keep the core library lightweight:

- [`rootcause-backtrace`](https://docs.rs/rootcause-backtrace) has a hook that adds a backtrace to each report. You can also add one only to the reports that you choose.
- [`rootcause-tracing`](https://docs.rs/rootcause-tracing) has a hook that adds the current [`tracing`](https://docs.rs/tracing) spans to each report, and a layer that records the fields of the spans.
- [`rootcause-preformat`](https://docs.rs/rootcause-preformat) creates a copy of a report where all values are formatted as strings. The copy can be sent to other threads, even if the original could not.

[`rootcause-internals`](https://docs.rs/rootcause-internals) has the low-level data structures. You do not need to use it directly.

## Coming from other libraries?

- **anyhow**: `Report` takes the place of `anyhow::Error`, and `report!` takes the place of `anyhow!`. `context` and `bail!` have the same names. See [`anyhow_migration.rs`](examples/anyhow_migration.rs) for how to migrate a program in steps.
- **error-stack**: `change_context` is called `context`, and `attach` has the same name. Instead of `Report<[C]>`, use a `ReportCollection<C>`.

|                                      | anyhow             | error-stack                     | rootcause                  |
| ------------------------------------ | ------------------ | ------------------------------- | -------------------------- |
| Error type in the function signature | No                 | Required                        | Optional                   |
| Structure of a report                | Chain of errors    | Tree of frames                  | Tree of contexts           |
| Attachments                          | No                 | Separate frames                 | Attached to a context      |
| Finding the attachments of a context | No attachments     | By walking the frames           | `node.attachments()`       |
| Several errors in one report         | No                 | Yes                             | Yes                        |
| Source location of each context      | No                 | Yes                             | Yes                        |
| Backtraces                           | Yes                | Yes                             | With `rootcause-backtrace` |
| `tracing` spans                      | No                 | With the `spantrace` feature    | With `rootcause-tracing`   |
| Serialization                        | With your own code | With `serde`, in a fixed format | With your own code         |
| Cloning                              | No                 | No                              | Yes                        |
| Values that are not `Send + Sync`    | No                 | No                              | Yes                        |
| Hooks                                | No                 | Formatting                      | Creation and formatting    |

This compares anyhow 1.0, error-stack 0.8 and rootcause 1.0.

In rootcause, a context and its attachments belong to the same node. See [Use the values in a report](#use-the-values-in-a-report) for an example.

rootcause does not implement `Serialize`, because the right format depends on the application. You can read all contexts, attachments and children of a report, and serialize them in the format that you need.

You can also use rootcause together with these libraries and with eyre. The `compat-anyhow1`, `compat-error-stack08` and `compat-eyre06` features have [conversions in both directions](https://docs.rs/rootcause/latest/rootcause/compat/).

## Stability

rootcause follows semantic versioning, as described in [Cargo's SemVer guidelines](https://doc.rust-lang.org/cargo/reference/semver.html). From version 1.0, you can upgrade within a major version without changing your code, except in the cases below. As in the standard library, an addition can also in rare cases require a small change, such as a type annotation.

- **Output**: The formatted output of a report can change in any version. The same applies to the information that is collected automatically, such as source locations. To handle an error in code, look for the types that you need instead of parsing the output.
- **Compatibility features**: Each `compat-*` feature supports one semver-compatible range of versions of another library, such as error-stack 0.8. Support for a new incompatible version is added as a new feature. We normally keep the existing features within a major version. We can remove one in a minor version if the supported versions of the other library are abandoned, yanked, or have a security issue that is not fixed.
- **Companion crates**: `rootcause-backtrace`, `rootcause-tracing` and `rootcause-preformat` follow the same rules, but can get a new major version independently of `rootcause`. For example, this can be necessary for a new incompatible version of `tracing`.
- **Internals**: `rootcause-internals`, and items that are hidden from the documentation, have no stability guarantee. The items that `rootcause` re-exports from `rootcause-internals` are covered.
- **Soundness**: If safe code can cause undefined behavior through one of these crates, and there is no compatible fix, we may make a breaking change in a minor or patch version.

## Minimum Supported Rust Version (MSRV)

The current MSRV of all crates is 1.89.0.

- Each release supports at least the five latest minor versions of Rust at that time. This gives you about six months to upgrade your compiler.
- An increase of the MSRV is not a breaking change, but only happens in a minor version.

## Acknowledgements

This library is inspired by [`anyhow`](https://docs.rs/anyhow), [`thiserror`](https://docs.rs/thiserror) and [`error-stack`](https://docs.rs/error-stack).

[`Report`]: https://docs.rs/rootcause/latest/rootcause/struct.Report.html

#### License

<sup>
Licensed under either of <a href="LICENSE-APACHE">Apache License, Version
2.0</a> or <a href="LICENSE-MIT">MIT license</a> at your option.
</sup>

<br>

<sub>
Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in this crate by you, as defined in the Apache-2.0 license, shall
be dual licensed as above, without any additional terms or conditions.
</sub>
