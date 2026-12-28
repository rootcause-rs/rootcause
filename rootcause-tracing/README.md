# rootcause-tracing

Adds [`tracing`](https://docs.rs/tracing) spans to [rootcause](https://docs.rs/rootcause) reports.

[![Crates.io](https://img.shields.io/crates/v/rootcause-tracing.svg)](https://crates.io/crates/rootcause-tracing)
[![Documentation](https://docs.rs/rootcause-tracing/badge.svg)](https://docs.rs/rootcause-tracing)
[![License: MIT/Apache-2.0](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](https://github.com/rootcause-rs/rootcause#license)

The spans show what the program was doing when an error happened, and with which values. This is especially useful in async code, where a backtrace mostly contains functions of the runtime.

```sh
cargo add rootcause rootcause-tracing tracing tracing-subscriber
```

Add the `RootcauseLayer` to your subscriber, and install the hook:

```rust
use rootcause::{hooks::Hooks, prelude::*};
use rootcause_tracing::{RootcauseLayer, SpanCollector};
use tracing_subscriber::layer::SubscriberExt;

#[tracing::instrument]
fn charge(amount: u32) -> Result<(), Report> {
    Err(report!("The card was declined"))
}

#[tracing::instrument]
fn checkout(user_id: u32) -> Result<(), Report> {
    charge(30).context("Failed to place the order")?;
    Ok(())
}

fn main() {
    let subscriber = tracing_subscriber::fmt().finish().with(RootcauseLayer);
    tracing::subscriber::set_global_default(subscriber).expect("a subscriber is already set");

    Hooks::new()
        .report_creation_hook(SpanCollector::new())
        .install()
        .expect("hooks are already installed");

    if let Err(report) = checkout(42) {
        eprintln!("{report}");
    }
}
```

This prints:

```text
 ● Failed to place the order
 ├ src/main.rs:12
 ├ Tracing spans:
 │ │ checkout{user_id=42}
 │ ╰─
 │
 ● The card was declined
 ├ src/main.rs:7
 ╰ Tracing spans:
   │ charge{amount=30}
   │ checkout{user_id=42}
   ╰─
```

If your program already builds a subscriber from layers, add `.with(RootcauseLayer)` to it. If it uses `tracing_subscriber::fmt::init()`, see the [documentation](https://docs.rs/rootcause-tracing) for a replacement that still reads `RUST_LOG`.

Reports do not contain spans that the subscriber disables. By default, `tracing_subscriber::fmt()` disables spans below the level `INFO`.

The layer records the values of the spans, so it is always needed. The hook is optional: you can use `attach_span` for single reports instead.

See [`tracing_spans.rs`](examples/tracing_spans.rs) for a longer example.

[`rootcause-backtrace`](https://docs.rs/rootcause-backtrace) adds backtraces instead, which show the functions that were called. You can use both at the same time.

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
