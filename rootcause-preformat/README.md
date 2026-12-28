# rootcause-preformat

Converts [rootcause](https://docs.rs/rootcause) reports to reports that only contain strings.

[![Crates.io](https://img.shields.io/crates/v/rootcause-preformat.svg)](https://crates.io/crates/rootcause-preformat)
[![Documentation](https://docs.rs/rootcause-preformat/badge.svg)](https://docs.rs/rootcause-preformat)
[![License: MIT/Apache-2.0](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](https://github.com/rootcause-rs/rootcause#license)

This is useful to:

- Send a `Local` report to another thread. The report that `preformat` returns is always `Send + Sync`.
- Modify a `Cloneable` report. A preformatted report is a new report, so it is always `Mutable`.
- Keep the text of the values as it is now. For example, the spans of `rootcause-tracing` are formatted when a report is printed, so they can contain values that were recorded after the error.

The result is still a report, so you can add context and attachments to it, and return it with `?`. It has the same structure and the same output as the original one. The values themselves are lost, so code can no longer search for a specific type of error.

```sh
cargo add rootcause rootcause-preformat
```

```rust
use std::{rc::Rc, thread};

use rootcause::{markers::Local, prelude::*};
use rootcause_preformat::{PreformatReportExt, PreformattedContext};

fn main() {
    let script: Rc<str> = "backup.lua".into();
    let report: Report<_, _, Local> = report!("The script failed").into_local().attach(script);

    // `report` cannot be sent to another thread, because it contains an `Rc`
    let preformatted: Report<PreformattedContext> = report.preformat();
    thread::spawn(move || eprintln!("{preformatted}")).join().unwrap();
}
```

This prints:

```text
 ● The script failed
 ├ src/main.rs:8
 ╰ backup.lua
```

If your own error type contains the original error, such as `BackupError::Write(io::Error)`, use `context_transform_nested`. It moves the error into your type, and keeps a preformatted version of it in the report. The [documentation](https://docs.rs/rootcause-preformat) describes this and the other methods.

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
