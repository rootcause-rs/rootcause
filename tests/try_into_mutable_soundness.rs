//! Soundness test for `Report::try_into_mutable`.
//!
//! When `try_into_mutable` succeeds, everything other threads did through
//! clones that they have since dropped must happen-before any access through
//! the mutable report. Otherwise that access is a data race, which Miri can
//! detect:
//!
//! ```text
//! cargo miri test --test try_into_mutable_soundness
//! ```
//!
//! The same bug was found in `Arc::get_mut`, see rust-lang/rust#51780.

use std::{sync::Mutex, thread};

use rootcause::{
    Report, handlers,
    markers::{Cloneable, SendSync},
};

#[test]
fn unlocked_access_after_other_thread_drops_clone() {
    let mut report: Report<Mutex<u32>, Cloneable, SendSync> =
        Report::new_sendsync_custom::<handlers::Any>(Mutex::new(0)).into_cloneable();
    let clone = report.clone();

    let thread = thread::spawn(move || {
        *clone.current_context().lock().unwrap() = 42;
        drop(clone);
    });

    // Joining the thread before this loop would hide the bug, since that also
    // synchronizes with the thread.
    let mut report = loop {
        match report.try_into_mutable() {
            Ok(report) => break report,
            Err(original) => {
                report = original;
                thread::yield_now();
            }
        }
    };

    assert_eq!(*report.current_context_mut().get_mut().unwrap(), 42);
    thread.join().unwrap();
}
