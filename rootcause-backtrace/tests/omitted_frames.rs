//! Tests for the number of omitted frames.

use rootcause_backtrace::{Backtrace, BacktraceEntry, BacktraceFilter};

fn shown_frames(backtrace: &Backtrace) -> usize {
    backtrace
        .entries
        .iter()
        .filter(|entry| matches!(entry, BacktraceEntry::Frame(_)))
        .count()
}

/// Captures twice from the same call depth, so that both see the same frames
#[inline(never)]
fn capture(filters: [&BacktraceFilter; 2]) -> [Backtrace; 2] {
    filters.map(|filter| Backtrace::capture(filter).expect("backtraces should be supported"))
}

#[test]
fn shown_and_omitted_frames_add_up() {
    let mut everything = BacktraceFilter::DEFAULT;
    everything.skipped_initial_crates = &[];
    everything.skipped_middle_crates = &[];
    everything.skipped_final_crates = &[];
    everything.max_entry_count = usize::MAX;

    let mut few_entries = BacktraceFilter::DEFAULT;
    few_entries.max_entry_count = 2;

    let mut only_middle = everything;
    only_middle.skipped_middle_crates = &["std", "core", "alloc"];

    for filter in [BacktraceFilter::DEFAULT, few_entries, only_middle] {
        let [all, filtered] = capture([&everything, &filter]);
        assert_eq!(all.total_omitted_frames, 0);
        assert_eq!(
            shown_frames(&filtered) + filtered.total_omitted_frames,
            shown_frames(&all),
            "{filter:?}"
        );
        assert!(filtered.total_omitted_frames > 0);
    }
}

#[test]
fn max_entry_count_is_never_exceeded() {
    fn nested(depth: usize, filter: &BacktraceFilter) -> Backtrace {
        if depth == 0 {
            return Backtrace::capture(filter).expect("backtraces should be supported");
        }
        // The iterator adds frames from `core`, which the filter replaces with notes
        (0..1)
            .map(|_| nested(depth - 1, filter))
            .fold(None, |_, backtrace| Some(backtrace))
            .unwrap()
    }

    for max_entry_count in 1..12 {
        let mut filter = BacktraceFilter::DEFAULT;
        filter.skipped_initial_crates = &[];
        filter.skipped_final_crates = &[];
        filter.max_entry_count = max_entry_count;
        let backtrace = nested(5, &filter);
        assert_eq!(backtrace.entries.len(), max_entry_count);
    }
}
