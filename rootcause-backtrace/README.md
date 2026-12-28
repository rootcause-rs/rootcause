# rootcause-backtrace

Backtraces for [rootcause](https://docs.rs/rootcause) reports.

[![Crates.io](https://img.shields.io/crates/v/rootcause-backtrace.svg)](https://crates.io/crates/rootcause-backtrace)
[![Documentation](https://docs.rs/rootcause-backtrace/badge.svg)](https://docs.rs/rootcause-backtrace)
[![License: MIT/Apache-2.0](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](https://github.com/rootcause-rs/rootcause#license)

By default, a report only contains the source location where each part of it was created. This crate can also add a backtrace, which shows the calls that led there.

```sh
cargo add rootcause rootcause-backtrace
```

Install the hook at the start of `main` to add a backtrace to every report. Each `.context(...)` creates a new report, so it also gets its own backtrace:

```rust
use rootcause::{hooks::Hooks, prelude::*};
use rootcause_backtrace::BacktraceCollector;

fn load_theme() -> Result<(), Report> {
    Err(report!("Unknown color"))
}

fn main() {
    Hooks::new()
        .report_creation_hook(BacktraceCollector::new_from_env())
        .install()
        .expect("hooks are already installed");

    if let Err(report) = load_theme() {
        eprintln!("{report}");
    }
}
```

This prints:

```text
 ● Unknown color
 ├ src/main.rs:5
 ╰ Backtrace
   │ load_theme - /home/alice/my-app/src/main.rs:5
   │ main       - /home/alice/my-app/src/main.rs:14
   │ note: 27 frame(s) omitted. For a complete backtrace, set RUST_BACKTRACE=full.
   ╰─
```

By default, a release build does not contain the information that a backtrace needs, and the reports then have no backtrace at all. To include it, add this to your `Cargo.toml`:

```toml
[profile.release]
strip = false
debug = "line-tables-only"
```

Capturing a backtrace takes time, even if the report is never printed. Only programs that install the hook pay this cost, so a library should leave it to the program that uses it.

See the [documentation](https://docs.rs/rootcause-backtrace) for:

- **Private paths**: The paths in a backtrace can contain private information, such as your user name.
- **Environment variables**: For example, `RUST_BACKTRACE=0` turns the hook off, and `RUST_BACKTRACE=full` shows more frames, with full paths.
- **Single reports**: You can use `attach_backtrace` instead of the hook.

If your program uses `tracing`, also consider [`rootcause-tracing`](https://docs.rs/rootcause-tracing). A backtrace shows which functions were called. The spans show what the program was doing, and with which values, and they are cheaper to capture. You can use both at the same time.

The supported Rust versions and the stability policy are the same as for [`rootcause`](https://github.com/rootcause-rs/rootcause#stability).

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
