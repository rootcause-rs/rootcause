#![deny(
    elided_lifetimes_in_paths,
    missing_docs,
    unsafe_code,
    rustdoc::invalid_rust_codeblocks,
    rustdoc::broken_intra_doc_links,
    missing_copy_implementations,
    unused_doc_comments
)]
// Extra checks on nightly
#![cfg_attr(nightly_extra_checks, feature(rustdoc_missing_doc_code_examples))]
#![cfg_attr(nightly_extra_checks, deny(rustdoc::missing_doc_code_examples))]

//! Stack backtrace attachment collector for rootcause error reports.
//!
//! This crate provides functionality to automatically capture and attach stack
//! backtraces to error reports. This is useful for debugging to see the call
//! stack that led to an error.
//!
//! # Quick Start
//!
//! ## Using Hooks (Automatic for All Errors)
//!
//! Register a backtrace collector as a hook to automatically capture backtraces
//! for all errors:
//!
//! ```
//! use rootcause::hooks::Hooks;
//! use rootcause_backtrace::BacktraceCollector;
//!
//! // Capture backtraces for all errors
//! Hooks::new()
//!     .report_creation_hook(BacktraceCollector::new_from_env())
//!     .install()
//!     .expect("failed to install hooks");
//!
//! // Now all errors automatically get backtraces!
//! fn example() -> rootcause::Report {
//!     rootcause::report!("something went wrong")
//! }
//! println!("{}", example().context("additional context"));
//! ```
//!
//! This will print a backtrace similar to the following:
//! ```text
//!  ● additional context
//!  ├ src/main.rs:12
//!  ├ Backtrace
//!  │ │ main - /build/src/main.rs:12
//!  │ │ note: 39 frame(s) omitted. For a complete backtrace, set RUST_BACKTRACE=full.
//!  │ ╰─
//!  │
//!  ● something went wrong
//!  ├ src/main.rs:10
//!  ╰ Backtrace
//!    │ example - /build/src/main.rs:10
//!    │ main    - /build/src/main.rs:12
//!    │ note: 40 frame(s) omitted. For a complete backtrace, set RUST_BACKTRACE=full.
//!    ╰─
//! ```
//!
//! ## Manual Attachment (Per-Error)
//!
//! Attach backtraces to specific errors using the extension trait:
//!
//! ```
//! use std::io;
//!
//! use rootcause::{Report, report};
//! use rootcause_backtrace::BacktraceExt;
//!
//! fn operation() -> Result<(), Report> {
//!     Err(report!("operation failed"))
//! }
//!
//! // Attach backtrace to the error in the Result
//! let result = operation().attach_backtrace();
//! ```
//!
//! # Environment Variables
//!
//! - `RUST_BACKTRACE=0` - Turns off [`BacktraceCollector::new_from_env`]
//! - `RUST_BACKTRACE=full` - Disables filtering and shows full paths
//! - `ROOTCAUSE_BACKTRACE` - Comma-separated options:
//!   - `leafs` - Only capture backtraces for leaf errors (errors without
//!     children)
//!   - `full_paths` - Show full file paths in backtraces
//!
//! # Path privacy
//!
//! By default, backtrace paths are shortened paths for improved readability,
//! but this may still expose private file system structure when a path is not
//! recognized as belonging to a known prefix (e.g., RUST_SRC).
//!
//! If exposing private file system paths is a concern, then we recommend using
//! the `--remap-path-prefix` option of `rustc` to remap source paths to
//! generic placeholders.
//!
//! A good default way to handle this is to set the following environment
//! variables when building your application for release:
//!
//! ```sh
//! export RUSTFLAGS="--remap-path-prefix=$HOME=/home/user --remap-path-prefix=$PWD=/build"
//! ```
//!
//! # Debugging symbols in release builds
//!
//! To ensure that backtraces contain useful symbol and source location
//! information in release builds, make sure to enable debug symbols in your
//! `Cargo.toml`:
//!
//! ```toml
//! [profile.release]
//! strip = false
//! # You can also set this to "line-tables-only" for smaller binaries
//! debug = true
//! ```
//!
//! # Filtering
//!
//! Control which frames appear in backtraces:
//!
//! ```
//! use rootcause_backtrace::{BacktraceCollector, BacktraceFilter};
//!
//! let mut filter = BacktraceFilter::DEFAULT;
//! filter.skipped_middle_crates = &["tokio"]; // Skip tokio frames in middle
//! filter.skipped_final_crates = &["std"]; // Skip std frames at end
//! filter.max_entry_count = 15; // Limit to 15 frames
//!
//! let mut collector = BacktraceCollector::new_from_env();
//! collector.filter = filter;
//! collector.capture_backtrace_for_reports_with_children = false; // Only leaf errors
//! ```

use std::{borrow::Cow, fmt, panic::Location, sync::OnceLock};

use backtrace::BytesOrWideString;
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

/// Stack backtrace information.
///
/// Contains a collection of stack frames representing the call stack
/// at the point where a report was created.
///
/// # Examples
///
/// Capture a backtrace manually:
///
/// ```
/// use rootcause_backtrace::{Backtrace, BacktraceFilter};
///
/// let backtrace = Backtrace::capture(&BacktraceFilter::DEFAULT);
/// if let Some(bt) = backtrace {
///     println!("Captured {} frames", bt.entries.len());
/// }
/// ```
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Backtrace {
    /// The entries in the backtrace, ordered from most recent to oldest.
    pub entries: Vec<BacktraceEntry>,
    /// Total number of frames that were omitted due to filtering.
    pub total_omitted_frames: usize,
}

/// A single entry in a stack backtrace.
///
/// # Examples
///
/// ```
/// use rootcause_backtrace::{Backtrace, BacktraceEntry, BacktraceFilter};
///
/// if let Some(bt) = Backtrace::capture(&BacktraceFilter::DEFAULT) {
///     for entry in &bt.entries {
///         match entry {
///             BacktraceEntry::Frame(_) => { /* a real call */ }
///             BacktraceEntry::OmittedFrames { count, skipped_crate } => {
///                 println!("Omitted {count} frames from {skipped_crate}");
///             }
///             _ => {}
///         }
///     }
/// }
/// ```
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum BacktraceEntry {
    /// A normal stack frame.
    Frame(Frame),
    /// A group of omitted frames from a specific crate.
    OmittedFrames {
        /// Number of omitted frames.
        count: usize,
        /// The name of the crate whose frames were omitted.
        skipped_crate: &'static str,
    },
}

/// A single stack frame in a backtrace.
///
/// Represents one function call in the call stack, including symbol information
/// and source location if available.
///
/// # Examples
///
/// ```
/// use rootcause_backtrace::{Backtrace, BacktraceEntry, BacktraceFilter};
///
/// if let Some(bt) = Backtrace::capture(&BacktraceFilter::DEFAULT) {
///     for entry in &bt.entries {
///         if let BacktraceEntry::Frame(frame) = entry {
///             println!("{}", frame.sym_demangled);
///         }
///     }
/// }
/// ```
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Frame {
    /// The demangled symbol name for this frame.
    pub sym_demangled: String,
    /// File path information for this frame, if available.
    pub frame_path: Option<FramePath>,
    /// Line number in the source file, if available.
    pub lineno: Option<u32>,
}

/// File path information for a stack frame.
///
/// Contains the raw path and processed components for better display
/// formatting.
///
/// # Examples
///
/// ```
/// use rootcause_backtrace::{Backtrace, BacktraceEntry, BacktraceFilter};
///
/// if let Some(bt) = Backtrace::capture(&BacktraceFilter::DEFAULT) {
///     for entry in &bt.entries {
///         if let BacktraceEntry::Frame(frame) = entry {
///             if let Some(path) = &frame.frame_path {
///                 println!("{}", path.raw_path);
///             }
///         }
///     }
/// }
/// ```
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct FramePath {
    /// The raw file path from the debug information.
    pub raw_path: String,
    /// The crate name if detected from the path.
    pub crate_name: Option<Cow<'static, str>>,
    /// Common path prefix information for shortening display.
    pub split_path: Option<FramePrefix>,
}

/// A common prefix for a frame path.
///
/// This struct represents a decomposed file path where a known prefix
/// has been identified and separated from the rest of the path.
///
/// # Examples
///
/// ```
/// use rootcause_backtrace::{Backtrace, BacktraceEntry, BacktraceFilter};
///
/// if let Some(bt) = Backtrace::capture(&BacktraceFilter::DEFAULT) {
///     for entry in &bt.entries {
///         if let BacktraceEntry::Frame(frame) = entry {
///             if let Some(prefix) = frame
///                 .frame_path
///                 .as_ref()
///                 .and_then(|p| p.split_path.as_ref())
///             {
///                 println!("[{}] {}", prefix.prefix_kind, prefix.suffix);
///             }
///         }
///     }
/// }
/// ```
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct FramePrefix {
    /// The kind of prefix used to identify this prefix.
    ///
    /// Examples: `"RUST_SRC"` for Rust standard library paths,
    /// `"CARGO"` for Cargo registry crate paths,
    /// `"ROOTCAUSE"` for rootcause library paths.
    pub prefix_kind: &'static str,
    /// The full prefix path that was removed from the original path.
    ///
    /// Example: `"/home/user/.cargo/registry/src/index.crates.
    /// io-1949cf8c6b5b557f"`
    pub prefix: String,
    /// The remaining path after the prefix was removed.
    ///
    /// Example: `"indexmap-2.12.1/src/map/core/entry.rs"`
    pub suffix: String,
}

/// Handler for formatting [`Backtrace`] attachments.
///
/// The const generic `SHOW_FULL_PATH` controls whether file paths are shown
/// in full or with common prefixes shortened.
///
/// # Examples
///
/// ```
/// use rootcause::report_attachment::ReportAttachment;
/// use rootcause_backtrace::{Backtrace, BacktraceFilter, BacktraceHandler};
///
/// if let Some(backtrace) = Backtrace::capture(&BacktraceFilter::DEFAULT) {
///     // SHOW_FULL_PATH = false: shortened paths
///     let _ = ReportAttachment::new_sendsync_custom::<BacktraceHandler<false>>(backtrace);
/// }
/// ```
#[derive(Copy, Clone)]
pub struct BacktraceHandler<const SHOW_FULL_PATH: bool>;

fn get_function_name(s: &str) -> &str {
    let mut word_start = 0usize;
    let mut word_end = 0usize;
    let mut angle_nesting_level = 0u64;
    let mut curly_nesting_level = 0u64;
    let mut potential_function_arrow = false;
    let mut inside_word = false;

    for (i, c) in s.char_indices() {
        if curly_nesting_level == 0 && angle_nesting_level == 0 {
            if !inside_word && unicode_ident::is_xid_start(c) {
                word_start = i;
                inside_word = true;
            } else if inside_word && !unicode_ident::is_xid_continue(c) {
                word_end = i;
                inside_word = false;
            }
        }

        let was_potential_function_arrow = potential_function_arrow;
        potential_function_arrow = c == '-';

        if c == '<' {
            angle_nesting_level = angle_nesting_level.saturating_add(1);
        } else if c == '>' && !was_potential_function_arrow {
            angle_nesting_level = angle_nesting_level.saturating_sub(1);
        } else if c == '{' {
            curly_nesting_level = curly_nesting_level.saturating_add(1);
            if !inside_word && curly_nesting_level == 1 && angle_nesting_level == 0 {
                word_start = i;
                inside_word = true;
            }
        } else if c == '}' {
            curly_nesting_level = curly_nesting_level.saturating_sub(1);
            if inside_word && curly_nesting_level == 0 {
                word_end = i + 1;
                inside_word = false;
            }
        }
    }

    if word_start < word_end {
        &s[word_start..word_end]
    } else {
        // We started at word start but never found an end; return rest of string
        &s[word_start..]
    }
}

impl<const SHOW_FULL_PATH: bool> AttachmentHandler<Backtrace> for BacktraceHandler<SHOW_FULL_PATH> {
    fn display(value: &Backtrace, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const MAX_UNWRAPPED_SYM_LENGTH: usize = 25;
        let mut max_seen_length = 0;
        for entry in &value.entries {
            if let BacktraceEntry::Frame(frame) = entry {
                let sym = get_function_name(&frame.sym_demangled);
                if sym.len() <= MAX_UNWRAPPED_SYM_LENGTH && sym.len() > max_seen_length {
                    max_seen_length = sym.len();
                }
            }
        }

        for entry in &value.entries {
            match entry {
                BacktraceEntry::OmittedFrames {
                    count,
                    skipped_crate,
                } => {
                    writeln!(
                        f,
                        "... omitted {count} frame(s) from crate '{skipped_crate}' ..."
                    )?;
                    continue;
                }
                BacktraceEntry::Frame(frame) => {
                    let sym = get_function_name(&frame.sym_demangled);

                    if sym.len() <= MAX_UNWRAPPED_SYM_LENGTH {
                        write!(f, "{:<max_seen_length$} - ", sym)?;
                    } else {
                        write!(f, "{sym}\n   - ")?;
                    }

                    if let Some(path) = &frame.frame_path {
                        if SHOW_FULL_PATH {
                            write!(f, "{}", path.raw_path)?;
                        } else if let Some(split_path) = &path.split_path {
                            write!(f, "[..]/{}", split_path.suffix)?;
                        } else {
                            write!(f, "{}", path.raw_path)?;
                        }

                        if let Some(lineno) = frame.lineno {
                            write!(f, ":{lineno}")?;
                        }
                    }
                    writeln!(f)?;
                }
            }
        }

        if value.total_omitted_frames > 0 {
            writeln!(
                f,
                "note: {} frame(s) omitted. For a complete backtrace, set RUST_BACKTRACE=full.",
                value.total_omitted_frames
            )?;
        }

        Ok(())
    }

    fn debug(value: &Backtrace, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        std::fmt::Debug::fmt(value, formatter)
    }

    fn preferred_formatting_style(
        backtrace: &Backtrace,
        _report_formatting_function: FormattingFunction,
    ) -> AttachmentFormattingStyle {
        // as anything other than display.
        // No reason to every print the Backtrace in the report
        AttachmentFormattingStyle::new(FormattingFunction::Display)
            .with_placement(if backtrace.entries.is_empty() {
                AttachmentFormattingPlacement::Hidden
            } else {
                AttachmentFormattingPlacement::InlineWithHeader {
                    header: "Backtrace",
                }
            })
            .with_priority(10)
    }
}

/// Attachment collector for capturing stack backtraces.
///
/// When registered as a report creation hook, this collector automatically
/// captures the current stack backtrace and attaches it as a [`Backtrace`]
/// attachment.
///
/// # Examples
///
/// Basic usage with default settings:
///
/// ```
/// use rootcause::hooks::Hooks;
/// use rootcause_backtrace::BacktraceCollector;
///
/// Hooks::new()
///     .report_creation_hook(BacktraceCollector::new_from_env())
///     .install()
///     .expect("failed to install hooks");
/// ```
///
/// Custom configuration:
///
/// ```
/// use rootcause::hooks::Hooks;
/// use rootcause_backtrace::{BacktraceCollector, BacktraceFilter};
///
/// let mut filter = BacktraceFilter::DEFAULT;
/// filter.max_entry_count = 30;
/// filter.show_full_path = true;
///
/// let mut collector = BacktraceCollector::new_from_env();
/// collector.filter = filter;
/// collector.capture_backtrace_for_reports_with_children = true;
///
/// Hooks::new()
///     .report_creation_hook(collector)
///     .install()
///     .expect("failed to install hooks");
/// ```
#[derive(Copy, Clone)]
#[non_exhaustive]
pub struct BacktraceCollector {
    /// Whether to capture backtraces.
    ///
    /// [`BacktraceCollector::new_from_env`] sets this to `false` if
    /// `RUST_BACKTRACE=0` is set.
    pub enabled: bool,

    /// Configuration for filtering and formatting backtrace frames.
    pub filter: BacktraceFilter,

    /// If set to true, a backtrace is captured for every report creation,
    /// including reports that have child reports (i.e., reports created with
    /// existing children). If set to false, a backtrace is captured only
    /// for reports created without any children. Reports created without
    /// children always receive a backtrace regardless of this setting.
    pub capture_backtrace_for_reports_with_children: bool,
}

/// Configuration for filtering frames from certain crates in a backtrace.
///
/// # Examples
///
/// Use default filtering:
///
/// ```
/// use rootcause_backtrace::BacktraceFilter;
///
/// let filter = BacktraceFilter::DEFAULT;
/// ```
///
/// Custom filtering to focus on application code:
///
/// ```
/// use rootcause_backtrace::BacktraceFilter;
///
/// let mut filter = BacktraceFilter::DEFAULT;
/// // Hide framework frames in the middle
/// filter.skipped_middle_crates = &["tokio", "hyper", "tower"];
/// // Hide runtime frames at the end
/// filter.skipped_final_crates = &["std", "tokio"];
/// // Show only the most relevant 10 frames
/// filter.max_entry_count = 10;
/// ```
#[derive(Copy, Clone, Debug)]
#[non_exhaustive]
pub struct BacktraceFilter {
    /// Set of crate names whose frames should be hidden when they appear
    /// at the beginning of a backtrace.
    pub skipped_initial_crates: &'static [&'static str],
    /// Set of crate names whose frames should be hidden when they appear
    /// in the middle of a backtrace.
    pub skipped_middle_crates: &'static [&'static str],
    /// Set of crate names whose frames should be hidden when they appear
    /// at the end of a backtrace.
    pub skipped_final_crates: &'static [&'static str],
    /// Maximum number of entries to include in the backtrace.
    pub max_entry_count: usize,
    /// Whether to show full file paths in the backtrace frames.
    pub show_full_path: bool,
}

impl BacktraceFilter {
    /// Default backtrace filter settings.
    pub const DEFAULT: Self = Self {
        skipped_initial_crates: &[
            "backtrace",
            "rootcause",
            "rootcause-backtrace",
            "rootcause-preformat",
            "core",
            "std",
            "alloc",
        ],
        skipped_middle_crates: &["std", "core", "alloc", "tokio"],
        skipped_final_crates: &["std", "core", "alloc", "tokio"],
        max_entry_count: 20,
        show_full_path: false,
    };
}

impl Default for BacktraceFilter {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Debug)]
struct RootcauseEnvOptions {
    rust_backtrace_disabled: bool,
    rust_backtrace_full: bool,
    backtrace_leafs_only: bool,
    show_full_path: bool,
}

impl RootcauseEnvOptions {
    fn get() -> &'static Self {
        static ROOTCAUSE_FLAGS: OnceLock<RootcauseEnvOptions> = OnceLock::new();

        ROOTCAUSE_FLAGS.get_or_init(|| {
            let rust_backtrace = std::env::var_os("RUST_BACKTRACE");
            let rust_backtrace_disabled = rust_backtrace.as_ref().is_some_and(|var| var == "0");
            let rust_backtrace_full = rust_backtrace.is_some_and(|var| var == "full");
            let mut show_full_path = rust_backtrace_full;
            let mut backtrace_leafs_only = false;
            if let Some(var) = std::env::var_os("ROOTCAUSE_BACKTRACE") {
                for v in var.to_string_lossy().split(',').map(str::trim) {
                    if v.eq_ignore_ascii_case("leafs") {
                        backtrace_leafs_only = true;
                    } else if v.eq_ignore_ascii_case("full_paths") {
                        show_full_path = true;
                    }
                }
            }
            RootcauseEnvOptions {
                rust_backtrace_disabled,
                rust_backtrace_full,
                backtrace_leafs_only,
                show_full_path,
            }
        })
    }
}

impl BacktraceCollector {
    /// Creates a new [`BacktraceCollector`] with default settings.
    ///
    /// Configuration is controlled by environment variables. By default,
    /// filtering is applied and backtraces are captured for all reports.
    ///
    /// # Environment Variables
    ///
    /// - `RUST_BACKTRACE=0` - Does not capture any backtraces
    /// - `RUST_BACKTRACE=full` - Disables all filtering and shows all frames
    /// - `ROOTCAUSE_BACKTRACE` - Comma-separated options:
    ///   - `leafs` - Only capture backtraces for leaf errors (errors without
    ///     children)
    ///   - `full_paths` - Show full file paths instead of shortened paths
    ///
    /// The `RUST_BACKTRACE=full` setting implies `full_paths` unless explicitly
    /// overridden by `ROOTCAUSE_BACKTRACE`.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::hooks::Hooks;
    /// use rootcause_backtrace::BacktraceCollector;
    ///
    /// // Respects RUST_BACKTRACE and ROOTCAUSE_BACKTRACE environment variables
    /// Hooks::new()
    ///     .report_creation_hook(BacktraceCollector::new_from_env())
    ///     .install()
    ///     .expect("failed to install hooks");
    /// ```
    pub fn new_from_env() -> Self {
        let env_options = RootcauseEnvOptions::get();
        let capture_backtrace_for_reports_with_children = !env_options.backtrace_leafs_only;

        Self {
            enabled: !env_options.rust_backtrace_disabled,
            filter: if env_options.rust_backtrace_full {
                BacktraceFilter {
                    skipped_initial_crates: &[],
                    skipped_middle_crates: &[],
                    skipped_final_crates: &[],
                    max_entry_count: usize::MAX,
                    show_full_path: env_options.show_full_path,
                }
            } else {
                BacktraceFilter {
                    show_full_path: env_options.show_full_path,
                    ..BacktraceFilter::DEFAULT
                }
            },
            capture_backtrace_for_reports_with_children,
        }
    }
}

impl ReportCreationHook for BacktraceCollector {
    fn on_local_creation(&self, mut report: ReportMut<'_, Dynamic, markers::Local>) {
        let do_capture = self.enabled
            && (self.capture_backtrace_for_reports_with_children || report.children().is_empty());
        if do_capture && let Some(backtrace) = Backtrace::capture(&self.filter) {
            let attachment = if self.filter.show_full_path {
                ReportAttachment::new_custom::<BacktraceHandler<true>>(backtrace)
            } else {
                ReportAttachment::new_custom::<BacktraceHandler<false>>(backtrace)
            };
            report.attachments_mut().push(attachment.into_dynamic());
        }
    }

    fn on_sendsync_creation(&self, mut report: ReportMut<'_, Dynamic, markers::SendSync>) {
        let do_capture = self.enabled
            && (self.capture_backtrace_for_reports_with_children || report.children().is_empty());
        if do_capture && let Some(backtrace) = Backtrace::capture(&self.filter) {
            let attachment = if self.filter.show_full_path {
                ReportAttachment::new_custom::<BacktraceHandler<true>>(backtrace)
            } else {
                ReportAttachment::new_custom::<BacktraceHandler<false>>(backtrace)
            };
            report.attachments_mut().push(attachment.into_dynamic());
        }
    }
}

const fn get_rootcause_backtrace_matcher(
    location: &'static Location<'static>,
) -> Option<(&'static str, usize)> {
    let file = location.file();

    let Some(prefix_len) = file.len().checked_sub("/src/lib.rs".len()) else {
        return None;
    };

    let (prefix, suffix) = file.split_at(prefix_len);
    // Detect the path separator from the actual Location::caller() path rather
    // than from a build-script-generated value. In cross-compilation environments
    // the build script and compiler may run on different platforms, so the build
    // script's idea of the host separator may not match what Location::caller()
    // produces.
    let sep = suffix.as_bytes()[0];
    if sep == b'/' {
        assert!(suffix.eq_ignore_ascii_case("/src/lib.rs"));
    } else {
        assert!(suffix.eq_ignore_ascii_case(r#"\src\lib.rs"#));
    }

    let (matcher_prefix, _) = file.split_at(prefix_len + 4);

    let mut splitter_prefix = prefix;
    while !splitter_prefix.is_empty() {
        let (new_prefix, last_char) = splitter_prefix.split_at(splitter_prefix.len() - 1);
        splitter_prefix = new_prefix;
        if last_char.as_bytes()[0] == sep {
            break;
        }
    }

    Some((matcher_prefix, splitter_prefix.len()))
}

const ROOTCAUSE_BACKTRACE_MATCHER: Option<(&str, usize)> =
    get_rootcause_backtrace_matcher(Location::caller());
const ROOTCAUSE_MATCHER: Option<(&str, usize)> =
    get_rootcause_backtrace_matcher(rootcause::__private::ROOTCAUSE_LOCATION);

impl Backtrace {
    /// Captures the current stack backtrace, applying optional filtering.
    ///
    /// Returns `None` if a backtrace could not be captured.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause_backtrace::{Backtrace, BacktraceFilter};
    ///
    /// if let Some(bt) = Backtrace::capture(&BacktraceFilter::DEFAULT) {
    ///     println!("Captured {} frames", bt.entries.len());
    /// }
    /// ```
    pub fn capture(filter: &BacktraceFilter) -> Option<Self> {
        let mut initial_filtering = !filter.skipped_initial_crates.is_empty();
        let mut entries: Vec<BacktraceEntry> = Vec::new();
        let mut total_frames = 0;

        let mut delayed_omitted_frame: Option<Frame> = None;
        let mut currently_omitted_crate_name: Option<&'static str> = None;
        let mut currently_omitted_frames = 0;

        backtrace::trace(|frame| {
            backtrace::resolve_frame(frame, |symbol| {
                // Don't consider frames without symbol names or filenames.
                let (Some(sym), Some(filename_raw)) = (symbol.name(), symbol.filename_raw()) else {
                    return;
                };
                total_frames += 1;

                if entries.len() >= filter.max_entry_count {
                    return;
                }

                let frame_path = FramePath::new(filename_raw);

                if initial_filtering {
                    if let Some(cur_crate_name) = &frame_path.crate_name
                        && filter.skipped_initial_crates.contains(&&**cur_crate_name)
                    {
                        return;
                    } else {
                        initial_filtering = false;
                    }
                }

                if let Some(cur_crate_name) = &frame_path.crate_name
                    && let Some(currently_omitted_crate_name) = &currently_omitted_crate_name
                    && cur_crate_name == currently_omitted_crate_name
                {
                    delayed_omitted_frame = None;
                    currently_omitted_frames += 1;
                    return;
                }

                if let Some(currently_omitted_crate_name) = currently_omitted_crate_name.take() {
                    if let Some(delayed_frame) = delayed_omitted_frame.take() {
                        entries.push(BacktraceEntry::Frame(delayed_frame));
                    } else {
                        entries.push(BacktraceEntry::OmittedFrames {
                            count: currently_omitted_frames,
                            skipped_crate: currently_omitted_crate_name,
                        });
                    }
                    currently_omitted_frames = 0;
                }

                if let Some(cur_crate_name) = &frame_path.crate_name
                    && let Some(skipped_crate) = filter
                        .skipped_middle_crates
                        .iter()
                        .find(|&crate_name| crate_name == cur_crate_name)
                {
                    currently_omitted_crate_name = Some(skipped_crate);
                    currently_omitted_frames = 1;
                    delayed_omitted_frame = Some(Frame {
                        sym_demangled: format!("{sym:#}"),
                        frame_path: Some(frame_path),
                        lineno: symbol.lineno(),
                    });
                    return;
                }

                entries.push(BacktraceEntry::Frame(Frame {
                    sym_demangled: format!("{sym:#}"),
                    frame_path: Some(frame_path),
                    lineno: symbol.lineno(),
                }));
            });

            true
        });

        if let Some(currently_omitted_crate_name) = currently_omitted_crate_name.take() {
            if let Some(delayed_frame) = delayed_omitted_frame.take() {
                entries.push(BacktraceEntry::Frame(delayed_frame));
            } else {
                entries.push(BacktraceEntry::OmittedFrames {
                    count: currently_omitted_frames,
                    skipped_crate: currently_omitted_crate_name,
                });
            }
        }

        // A note about omitted frames and the frame after it are added together, so
        // there can be one entry too many
        entries.truncate(filter.max_entry_count);

        while let Some(last) = entries.last() {
            match last {
                BacktraceEntry::Frame(frame) => {
                    let mut skip = false;
                    if let Some(frame_path) = &frame.frame_path
                        && let Some(crate_name) = &frame_path.crate_name
                        && filter.skipped_final_crates.contains(&&**crate_name)
                    {
                        skip = true;
                    } else if frame.sym_demangled == "__libc_start_call_main"
                        || frame.sym_demangled == "__libc_start_main_impl"
                    {
                        skip = true;
                    } else if let Some(frame_path) = &frame.frame_path
                        && frame.sym_demangled == "_start"
                        && frame_path.raw_path.contains("zig/libc/glibc")
                    {
                        skip = true;
                    }

                    if skip {
                        entries.pop();
                    } else {
                        break;
                    }
                }
                BacktraceEntry::OmittedFrames { skipped_crate, .. } => {
                    if filter.skipped_final_crates.contains(skipped_crate) {
                        entries.pop();
                    } else {
                        break;
                    }
                }
            }
        }

        let shown_frames = entries
            .iter()
            .filter(|entry| matches!(entry, BacktraceEntry::Frame(_)))
            .count();
        let total_omitted_frames = total_frames - shown_frames;

        if total_frames == 0 {
            None
        } else {
            Some(Self {
                entries,
                total_omitted_frames,
            })
        }
    }
}

/// Matches Rust standard library source paths and returns the crate name and byte offset.
///
/// Recognised paths:
/// - `/lib/rustlib/src/rust/library/{std|core|alloc}/src/…`
/// - `^/rustc/{40-hex-char hash}/library/{std|core|alloc}/src/…`
fn match_std_library_path(path: &str) -> Option<(&'static str, usize)> {
    const STD_CRATES: [&str; 3] = ["std", "core", "alloc"];

    let (prefix, after_library) = path.split_once("/library/")?;

    // The prefix must end with "/lib/rustlib/src/rust" or *be* "/rustc/{40 hex chars}"
    let valid_prefix = prefix.ends_with("/lib/rustlib/src/rust")
        || prefix
            .strip_prefix("/rustc/")
            .is_some_and(|hash| hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()));

    if !valid_prefix {
        return None;
    }

    // after_library is "{std|core|alloc}/src/…"; split on "/src/" to isolate the crate name.
    let (crate_name, _) = after_library.split_once("/src/")?;
    let crate_name = STD_CRATES
        .iter()
        .copied()
        .find(|&name| name == crate_name)?;

    let crate_start = prefix.len() + "/library/".len();
    Some((crate_name, crate_start))
}

/// Matches Cargo registry source paths and returns the crate name and its byte offset.
///
/// Recognised paths:
/// - `/.cargo/registry/src/{index}-{16-hex-char hash}/{crate}-{version}/src/…`
fn match_cargo_registry_path(path: &str) -> Option<(&str, usize)> {
    let (before_registry, after_registry) = path.split_once("/registry/src/")?;

    // Consume the "{index}-{16-hex-char}" directory component.
    let (index_hash, after_index) = after_registry.split_once('/')?;
    let (_, hash) = index_hash.rsplit_once('-')?;
    if hash.len() != 16 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }

    // after_index is "{crate}-{version}/src/…"; split on "/src/" to isolate "{crate}-{version}".
    let (crate_version, _) = after_index.split_once("/src/")?;

    // create names + version numbers can be really silly. However crate names can't contain dots
    // So find the first dot and split (crate-name-0.1.0-alpha into crate-name-0)
    // Then right split on dash (crate-name-0 to crate-name)
    let (crate_name, _) = crate_version.split_once('.')?;
    let (crate_name, _) = crate_name.rsplit_once('-')?;

    let crate_start_abs = before_registry.len() + "/registry/src/".len() + index_hash.len() + 1;
    Some((crate_name, crate_start_abs))
}

/// Whether `\` separates directories in the paths of this program.
///
/// This is the case when running on Windows, and also when the program was
/// cross-compiled from Windows, since the paths are those of the build machine.
/// Elsewhere `\` can be part of a file name.
const BACKSLASH_IS_SEPARATOR: bool = cfg!(windows) || contains_backslash(file!());

const fn contains_backslash(path: &str) -> bool {
    let mut bytes = path.as_bytes();
    while let [first, rest @ ..] = bytes {
        if *first == b'\\' {
            return true;
        }
        bytes = rest;
    }
    false
}

impl FramePath {
    fn new(path: BytesOrWideString<'_>) -> Self {
        Self::new_with_separators(path, BACKSLASH_IS_SEPARATOR)
    }

    fn new_with_separators(path: BytesOrWideString<'_>, backslash_is_separator: bool) -> Self {
        let path_str = path.to_string();
        // Only used for matching. The replacement has the same length, so offsets
        // are also valid for the original path.
        let normalized_path = if backslash_is_separator {
            Cow::Owned(path_str.replace('\\', "/"))
        } else {
            Cow::Borrowed(path_str.as_str())
        };

        if let Some((crate_name, crate_start)) = match_std_library_path(&normalized_path) {
            let raw_path = path.to_str_lossy().into_owned();
            let (prefix, suffix) = (&path_str[..crate_start - 1], &path_str[crate_start..]);

            Self {
                raw_path,
                split_path: Some(FramePrefix {
                    prefix_kind: "RUST_SRC",
                    prefix: prefix.to_string(),
                    suffix: suffix.to_string(),
                }),
                crate_name: Some(crate_name.to_string().into()),
            }
        } else if let Some((crate_name, crate_start)) = match_cargo_registry_path(&normalized_path)
        {
            let raw_path = path.to_str_lossy().into_owned();
            let (prefix, suffix) = (&path_str[..crate_start - 1], &path_str[crate_start..]);

            Self {
                raw_path,
                crate_name: Some(crate_name.to_string().into()),
                split_path: Some(FramePrefix {
                    prefix_kind: "CARGO",
                    prefix: prefix.to_string(),
                    suffix: suffix.to_string(),
                }),
            }
        } else if let Some((rootcause_matcher_prefix, rootcause_splitter_prefix_len)) =
            ROOTCAUSE_MATCHER
            && path_str.starts_with(rootcause_matcher_prefix)
        {
            let raw_path = path.to_str_lossy().into_owned();
            let (prefix, suffix) = (
                &path_str[..rootcause_splitter_prefix_len],
                &path_str[rootcause_splitter_prefix_len + 1..],
            );
            Self {
                raw_path,
                split_path: Some(FramePrefix {
                    prefix_kind: "ROOTCAUSE",
                    prefix: prefix.to_string(),
                    suffix: suffix.to_string(),
                }),
                crate_name: Some(Cow::Borrowed("rootcause")),
            }
        } else if let Some((rootcause_matcher_prefix, rootcause_splitter_prefix_len)) =
            ROOTCAUSE_BACKTRACE_MATCHER
            && path_str.starts_with(rootcause_matcher_prefix)
        {
            let raw_path = path.to_str_lossy().into_owned();
            let (prefix, suffix) = (
                &path_str[..rootcause_splitter_prefix_len],
                &path_str[rootcause_splitter_prefix_len + 1..],
            );
            Self {
                raw_path,
                split_path: Some(FramePrefix {
                    prefix_kind: "ROOTCAUSE",
                    prefix: prefix.to_string(),
                    suffix: suffix.to_string(),
                }),
                crate_name: Some(Cow::Borrowed("rootcause-backtrace")),
            }
        } else {
            let raw_path = path.to_str_lossy().into_owned();
            Self {
                raw_path,
                crate_name: None,
                split_path: None,
            }
        }
    }
}

/// Extension trait for attaching backtraces to reports.
///
/// This trait provides methods to easily attach a captured backtrace to a
/// report or to the error contained within a `Result`.
///
/// # Examples
///
/// Attach backtrace to a report:
///
/// ```
/// use std::io;
///
/// use rootcause::report;
/// use rootcause_backtrace::BacktraceExt;
///
/// let report = report!(io::Error::other("An error occurred")).attach_backtrace();
/// ```
///
/// Attach backtrace to a `Result`:
///
/// ```
/// use std::io;
///
/// use rootcause::{Report, report};
/// use rootcause_backtrace::BacktraceExt;
///
/// fn might_fail() -> Result<(), Report> {
///     Err(report!(io::Error::other("operation failed")).into_dynamic())
/// }
///
/// let result = might_fail().attach_backtrace();
/// ```
///
/// Use a custom filter:
///
/// ```
/// use std::io;
///
/// use rootcause::report;
/// use rootcause_backtrace::{BacktraceExt, BacktraceFilter};
///
/// let mut filter = BacktraceFilter::DEFAULT;
/// filter.max_entry_count = 50;
/// filter.show_full_path = true;
///
/// let report = report!(io::Error::other("detailed error")).attach_backtrace_with_filter(&filter);
/// ```
pub trait BacktraceExt: Sized {
    /// Attaches a captured backtrace to the report using the default filter.
    ///
    /// The filter can be changed with the same environment variables as
    /// [`BacktraceCollector::new_from_env`].
    ///
    /// # Examples
    ///
    /// ```
    /// use std::io;
    ///
    /// use rootcause::report;
    /// use rootcause_backtrace::BacktraceExt;
    ///
    /// let report = report!(io::Error::other("error")).attach_backtrace();
    /// ```
    fn attach_backtrace(self) -> Self {
        self.attach_backtrace_with_filter(&BacktraceCollector::new_from_env().filter)
    }

    /// Attaches a captured backtrace to the report using the specified filter.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::io;
    ///
    /// use rootcause::report;
    /// use rootcause_backtrace::{BacktraceExt, BacktraceFilter};
    ///
    /// let mut filter = BacktraceFilter::DEFAULT;
    /// filter.max_entry_count = 10;
    ///
    /// let report = report!(io::Error::other("error")).attach_backtrace_with_filter(&filter);
    /// ```
    fn attach_backtrace_with_filter(self, filter: &BacktraceFilter) -> Self;
}

impl<C: ?Sized, T> BacktraceExt for Report<C, markers::Mutable, T>
where
    Backtrace: ObjectMarkerFor<T>,
{
    fn attach_backtrace_with_filter(mut self, filter: &BacktraceFilter) -> Self {
        if let Some(backtrace) = Backtrace::capture(filter) {
            if filter.show_full_path {
                self = self.attach_custom::<BacktraceHandler<true>, _>(backtrace);
            } else {
                self = self.attach_custom::<BacktraceHandler<false>, _>(backtrace);
            }
        }
        self
    }
}

impl<C: ?Sized, V, T> BacktraceExt for Result<V, Report<C, markers::Mutable, T>>
where
    Backtrace: ObjectMarkerFor<T>,
{
    fn attach_backtrace_with_filter(self, filter: &BacktraceFilter) -> Self {
        match self {
            Ok(v) => Ok(v),
            Err(report) => Err(report.attach_backtrace_with_filter(filter)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── FramePath::new ────────────────────────────────────────────────────────

    #[track_caller]
    fn check_frame_path(path: &str, crate_name: &str, prefix: &str, suffix: &str) {
        let frame_path =
            FramePath::new_with_separators(BytesOrWideString::Bytes(path.as_bytes()), true);
        assert_eq!(frame_path.raw_path, path);
        assert_eq!(frame_path.crate_name.as_deref(), Some(crate_name));
        let split_path = frame_path.split_path.expect("should be split");
        assert_eq!(split_path.prefix, prefix);
        assert_eq!(split_path.suffix, suffix);
    }

    #[test]
    fn frame_path_windows_std() {
        let hash = "a".repeat(40);
        check_frame_path(
            &format!(r"/rustc/{hash}\library\std\src\panicking.rs"),
            "std",
            &format!(r"/rustc/{hash}\library"),
            r"std\src\panicking.rs",
        );
        check_frame_path(
            &format!(r"/rustc/{hash}/library\core\src\option.rs"),
            "core",
            &format!(r"/rustc/{hash}/library"),
            r"core\src\option.rs",
        );
    }

    #[test]
    fn frame_path_windows_cargo_registry() {
        let registry = r"C:\Users\user\.cargo\registry\src\index.crates.io-6f17d22bba15001f";
        check_frame_path(
            &format!(r"{registry}\serde-1.0.210\src\lib.rs"),
            "serde",
            registry,
            r"serde-1.0.210\src\lib.rs",
        );
    }

    #[test]
    fn frame_path_backslash_in_file_name() {
        let hash = "a".repeat(40);
        let path = format!(r"/rustc/{hash}\library\std\src\panicking.rs");
        let frame_path =
            FramePath::new_with_separators(BytesOrWideString::Bytes(path.as_bytes()), false);
        assert_eq!(frame_path.raw_path, path);
        assert_eq!(frame_path.crate_name, None);
        assert!(frame_path.split_path.is_none());
    }

    // ── match_std_library_path ────────────────────────────────────────────────

    #[test]
    fn std_path_rustlib_std() {
        let path = "/home/user/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/lib/rustlib/src/rust/library/std/src/io/mod.rs";
        let (name, pos) = match_std_library_path(path).expect("should match");
        assert_eq!(name, "std");
        assert_eq!(&path[pos..], "std/src/io/mod.rs");
    }

    #[test]
    fn std_path_rustlib_core() {
        let path = "/home/user/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/lib/rustlib/src/rust/library/core/src/option.rs";
        let (name, pos) = match_std_library_path(path).expect("should match");
        assert_eq!(name, "core");
        assert_eq!(&path[pos..], "core/src/option.rs");
    }

    #[test]
    fn std_path_rustlib_alloc() {
        let path = "/home/user/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/lib/rustlib/src/rust/library/alloc/src/vec/mod.rs";
        let (name, pos) = match_std_library_path(path).expect("should match");
        assert_eq!(name, "alloc");
        assert_eq!(&path[pos..], "alloc/src/vec/mod.rs");
    }

    #[test]
    fn std_path_rustc_hash() {
        let hash = "a".repeat(40);
        let path = format!("/rustc/{hash}/library/std/src/panicking.rs");
        let (name, pos) = match_std_library_path(&path).expect("should match");
        assert_eq!(name, "std");
        assert_eq!(&path[pos..], "std/src/panicking.rs");
    }

    #[test]
    fn std_path_no_match_unknown_crate() {
        let path = "/lib/rustlib/src/rust/library/unknown/src/lib.rs";
        assert!(match_std_library_path(path).is_none());
    }

    #[test]
    fn std_path_no_match_rustc_hash_too_short() {
        let short_hash = "a".repeat(39);
        let path = format!("/rustc/{short_hash}/library/std/src/lib.rs");
        assert!(match_std_library_path(&path).is_none());
    }

    #[test]
    fn std_path_no_match_rustc_hash_not_at_root() {
        let hash = "a".repeat(40);
        let path = format!("/prefix/rustc/{hash}/library/std/src/lib.rs");
        assert!(match_std_library_path(&path).is_none());
    }

    #[test]
    fn std_path_no_match_rustc_hash_non_hex() {
        let hash = "z".repeat(40);
        let path = format!("/rustc/{hash}/library/std/src/lib.rs");
        assert!(match_std_library_path(&path).is_none());
    }

    #[test]
    fn std_path_no_match_missing_src_segment() {
        let path = "/lib/rustlib/src/rust/library/std/nosrc/io.rs";
        assert!(match_std_library_path(path).is_none());
    }

    #[test]
    fn std_path_no_match_cargo_registry_path() {
        // A cargo registry path should not match the std matcher.
        let path = "/home/user/.cargo/registry/src/index.crates.io-6f17d22bba15001f/serde-1.0.210/src/lib.rs";
        assert!(match_std_library_path(path).is_none());
    }

    // ── match_cargo_registry_path ─────────────────────────────────────────────

    #[test]
    fn cargo_path_simple_crate() {
        let path = "/home/user/.cargo/registry/src/index.crates.io-6f17d22bba15001f/serde-1.0.210/src/lib.rs";
        let (name, pos) = match_cargo_registry_path(path).expect("should match");
        assert_eq!(name, "serde");
        assert_eq!(&path[pos..], "serde-1.0.210/src/lib.rs");
    }

    #[test]
    fn cargo_path_hyphenated_crate_name() {
        let path = "/home/user/.cargo/registry/src/index.crates.io-6f17d22bba15001f/my-cool-crate-0.3.1/src/lib.rs";
        let (name, pos) = match_cargo_registry_path(path).expect("should match");
        assert_eq!(name, "my-cool-crate");
        assert_eq!(&path[pos..], "my-cool-crate-0.3.1/src/lib.rs");
    }

    #[test]
    fn cargo_path_prerelease_version() {
        let path = "/home/user/.cargo/registry/src/index.crates.io-6f17d22bba15001f/cratename-1.0.0-2beta/src/lib.rs";
        let (name, pos) = match_cargo_registry_path(path).expect("should match");
        assert_eq!(name, "cratename");
        assert_eq!(&path[pos..], "cratename-1.0.0-2beta/src/lib.rs");
    }

    #[test]
    fn cargo_path_no_match_hash_too_short() {
        let path = "/home/user/.cargo/registry/src/index.crates.io-6f17d22bba1500/serde-1.0.210/src/lib.rs";
        assert!(match_cargo_registry_path(path).is_none());
    }

    #[test]
    fn cargo_path_no_match_hash_non_hex() {
        let path = "/home/user/.cargo/registry/src/index.crates.io-zzzzzzzzzzzzzzzz/serde-1.0.210/src/lib.rs";
        assert!(match_cargo_registry_path(path).is_none());
    }

    #[test]
    fn cargo_path_no_match_missing_src_segment() {
        let path = "/home/user/.cargo/registry/src/index.crates.io-6f17d22bba15001f/serde-1.0.210/nosrc/lib.rs";
        assert!(match_cargo_registry_path(path).is_none());
    }

    #[test]
    fn cargo_path_no_match_no_version() {
        let path =
            "/home/user/.cargo/registry/src/index.crates.io-6f17d22bba15001f/serde/src/lib.rs";
        assert!(match_cargo_registry_path(path).is_none());
    }

    #[test]
    fn cargo_path_no_match_std_library_path() {
        let path = "/lib/rustlib/src/rust/library/std/src/io/mod.rs";
        assert!(match_cargo_registry_path(path).is_none());
    }
}
