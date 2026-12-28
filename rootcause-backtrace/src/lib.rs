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

//! Backtraces for [`rootcause`] reports.
//!
//! By default, a report only contains the source location where each part of it
//! was created. This crate can also add a backtrace, which shows the calls that
//! led there.
//!
//! # Adding a backtrace to every report
//!
//! Install a [`BacktraceCollector`] at the start of `main`. Each
//! `.context(...)` creates a new report, so it also gets its own backtrace:
//!
//! ```
//! use rootcause::{hooks::Hooks, prelude::*};
//! use rootcause_backtrace::BacktraceCollector;
//!
//! fn load_theme() -> Result<(), Report> {
//!     Err(report!("Unknown color"))
//! }
//!
//! fn main() {
//!     Hooks::new()
//!         .report_creation_hook(BacktraceCollector::new_from_env())
//!         .install()
//!         .expect("hooks are already installed");
//!
//!     if let Err(report) = load_theme() {
//!         eprintln!("{report}");
//! #         assert_eq!(report.attachments().len(), 2);
//!     }
//! }
//! ```
//!
//! This prints:
//!
//! ```text
//!  ● Unknown color
//!  ├ src/main.rs:5
//!  ╰ Backtrace
//!    │ load_theme - /home/alice/my-app/src/main.rs:5
//!    │ main       - /home/alice/my-app/src/main.rs:14
//!    │ note: 27 frame(s) omitted. For a complete backtrace, set RUST_BACKTRACE=full.
//!    ╰─
//! ```
//!
//! Capturing a backtrace takes time, even if the report is never printed. If
//! your program creates many reports, set
//! [`capture_backtrace_for_reports_with_children`](BacktraceCollector::capture_backtrace_for_reports_with_children)
//! to `false`. Only the original error then has a backtrace, and not the
//! contexts that are added to it. You can also add backtraces only to single
//! reports.
//!
//! # Adding a backtrace to a single report
//!
//! Call [`attach_backtrace`](BacktraceExt::attach_backtrace) where the error
//! happens. If you call it on the `Result` of a function, that function has
//! already returned, and is not in the backtrace:
//!
//! ```
//! use rootcause::prelude::*;
//! use rootcause_backtrace::BacktraceExt;
//!
//! fn load_theme() -> Result<(), Report> {
//!     Err(report!("Unknown color").attach_backtrace())
//! }
//! # assert_eq!(load_theme().unwrap_err().attachments().len(), 2);
//! ```
//!
//! # Environment variables
//!
//! These variables are read once, when the first backtrace or collector is
//! created:
//!
//! | Variable                         | Effect                                                              |
//! | -------------------------------- | ------------------------------------------------------------------- |
//! | `RUST_BACKTRACE=0`               | Turns off the hook from [`BacktraceCollector::new_from_env`]        |
//! | `RUST_BACKTRACE=full`            | Shows all frames that have debug information, with full paths       |
//! | `ROOTCAUSE_BACKTRACE=leafs`      | The hook only captures backtraces for reports without children      |
//! | `ROOTCAUSE_BACKTRACE=full_paths` | Shows full paths                                                    |
//!
//! You can combine the options of `ROOTCAUSE_BACKTRACE` with a comma. If no
//! variable is set, backtraces are captured. This is different from the
//! standard library. An explicit call to `attach_backtrace` always captures a
//! backtrace.
//!
//! # Release builds
//!
//! By default, a release build does not contain the information that a
//! backtrace needs, and the reports then have no backtrace at all. Add this to
//! your `Cargo.toml`:
//!
//! ```toml
//! [profile.release]
//! strip = false
//! debug = "line-tables-only"
//! ```
//!
//! # Private paths
//!
//! The paths in a backtrace can contain private information, such as your user
//! name. Only the paths of the standard library and of dependencies from a
//! registry such as crates.io are shortened, and not if full paths are enabled.
//! The paths of your own code, and of git and path dependencies, are shown in
//! full.
//!
//! With Rust 1.101 or later, Cargo can replace the private parts of all paths:
//!
//! ```toml
//! [profile.release]
//! trim-paths = "object"
//! ```
//!
//! With older versions, set this variable when you build, in the root directory
//! of your project:
//!
//! ```sh
//! export RUSTFLAGS="--remap-path-prefix=$HOME=/home/user --remap-path-prefix=$PWD=/build"
//! ```
//!
//! # Choosing the frames
//!
//! By default, a backtrace has at most 20 entries. Several consecutive frames of
//! the standard library or of tokio are replaced with a note, but a single one
//! between other frames is still shown. Use a [`BacktraceFilter`] to change this:
//!
//! ```
//! use rootcause_backtrace::BacktraceCollector;
//!
//! let mut collector = BacktraceCollector::new_from_env();
//! // Keep all frames if `RUST_BACKTRACE=full` is set
//! if std::env::var_os("RUST_BACKTRACE").is_none_or(|value| value != "full") {
//!     collector.filter.max_entry_count = 50;
//!     collector.filter.skipped_middle_crates = &["std", "core", "alloc", "tokio", "hyper"];
//! }
//! ```
//!
//! This only changes the hook. For a single report, use
//! [`attach_backtrace_with_filter`](BacktraceExt::attach_backtrace_with_filter).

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

/// A captured backtrace.
///
/// You can find it in a report like any other attachment. This is useful to
/// process the frames yourself, for example to send them to an error tracking
/// service.
///
/// # Examples
///
/// ```
/// use rootcause::prelude::*;
/// use rootcause_backtrace::{Backtrace, BacktraceEntry, BacktraceExt};
///
/// let report: Report = report!("Unknown color").attach_backtrace();
/// let backtrace: Option<&Backtrace> = report
///     .attachments()
///     .iter()
///     .find_map(|attachment| attachment.downcast_inner());
/// if let Some(backtrace) = backtrace {
///     for entry in &backtrace.entries {
///         if let BacktraceEntry::Frame(frame) = entry {
///             println!("{}", frame.sym_demangled);
///         }
///     }
/// }
/// ```
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Backtrace {
    /// The entries, starting with the most recent call.
    pub entries: Vec<BacktraceEntry>,
    /// The number of frames that the filter left out.
    pub total_omitted_frames: usize,
}

/// An entry of a [`Backtrace`].
///
/// See [`Backtrace`] for an example.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum BacktraceEntry {
    /// A function call.
    Frame(Frame),
    /// Several consecutive calls in the same crate, which the filter left out.
    OmittedFrames {
        /// The number of calls.
        count: usize,
        /// The name of the crate.
        skipped_crate: &'static str,
    },
}

/// A function call in a [`Backtrace`].
///
/// See [`Backtrace`] for an example.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Frame {
    /// The name of the function, including its path.
    pub sym_demangled: String,
    /// The path of the source file, if it is known.
    pub frame_path: Option<FramePath>,
    /// The line number, if it is known.
    pub lineno: Option<u32>,
}

/// The path of the source file of a [`Frame`].
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct FramePath {
    /// The path as it is stored in the debug information.
    pub raw_path: String,
    /// The name of the crate, if it is part of the path.
    pub crate_name: Option<Cow<'static, str>>,
    /// The path, split into a known prefix and the rest. This is `None` if the
    /// prefix is not known, which is normally the case for your own code.
    pub split_path: Option<FramePrefix>,
}

/// A path that is split into a known prefix and the rest.
///
/// The output only shows the suffix, unless full paths are enabled.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct FramePrefix {
    /// Which kind of path this is.
    ///
    /// Examples: `"RUST_SRC"` for Rust standard library paths,
    /// `"CARGO"` for Cargo registry crate paths,
    /// `"ROOTCAUSE"` for rootcause library paths.
    pub prefix_kind: &'static str,
    /// The full prefix path that was removed from the original path.
    ///
    /// Example: `"/home/user/.cargo/registry/src/example.com-1949cf8c6b5b557f"`
    pub prefix: String,
    /// The remaining path after the prefix was removed.
    ///
    /// Example: `"indexmap-2.12.1/src/map/core/entry.rs"`
    pub suffix: String,
}

/// The handler for [`Backtrace`] attachments.
///
/// If `SHOW_FULL_PATH` is `false`, known prefixes of the paths are left out.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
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

/// A report creation hook that adds a [`Backtrace`] to each report.
///
/// See the [crate documentation](self) for how to install it.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Copy, Clone)]
#[non_exhaustive]
pub struct BacktraceCollector {
    /// Whether to capture backtraces.
    ///
    /// [`BacktraceCollector::new_from_env`] sets this to `false` if
    /// `RUST_BACKTRACE=0` is set. It has no effect on
    /// [`attach_backtrace`](BacktraceExt::attach_backtrace).
    pub enabled: bool,

    /// Which frames are included.
    pub filter: BacktraceFilter,

    /// Whether to capture a backtrace for reports that have children.
    ///
    /// If this is `false`, only the original error has a backtrace, and not the
    /// contexts that are added to it later.
    pub capture_backtrace_for_reports_with_children: bool,
}

/// Decides which frames a [`Backtrace`] includes.
///
/// The type is `#[non_exhaustive]`, so start from [`BacktraceFilter::DEFAULT`]
/// and change its fields. See the [crate documentation](self) for an example.
///
/// The crates are recognized by the path of their source files. This works for
/// the standard library, for dependencies from a registry such as crates.io,
/// and for rootcause itself.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Copy, Clone, Debug)]
#[non_exhaustive]
pub struct BacktraceFilter {
    /// Leaves out the most recent calls, as long as they are in one of these
    /// crates.
    ///
    /// This removes the calls that capture the backtrace and create the report.
    pub skipped_initial_crates: &'static [&'static str],
    /// Replaces several consecutive calls in one of these crates with a note.
    ///
    /// A single call is still shown.
    pub skipped_middle_crates: &'static [&'static str],
    /// Leaves out the oldest calls, as long as they are in one of these crates.
    ///
    /// This removes the calls that start the program or thread.
    pub skipped_final_crates: &'static [&'static str],
    /// The maximum number of entries. The most recent calls are kept.
    pub max_entry_count: usize,
    /// Whether the output contains full paths.
    pub show_full_path: bool,
}

impl BacktraceFilter {
    /// The filter that is used if you do not choose one.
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
    /// Creates a collector that is configured with [environment
    /// variables](self#environment-variables).
    ///
    /// If no variable is set, it captures a backtrace for each report, with
    /// [`BacktraceFilter::DEFAULT`].
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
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

/// Takes the path of a `src/lib.rs`. Returns the path of its `src` directory, and
/// the byte offset of the crate directory in that path.
const fn get_rootcause_backtrace_matcher(file: &'static str) -> Option<(&'static str, usize)> {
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

    // Windows paths can contain both separators, for example if the start of the
    // path was remapped.
    let mut crate_start = prefix.len();
    while crate_start > 0 {
        let previous = prefix.as_bytes()[crate_start - 1];
        if previous == b'/' || previous == sep {
            break;
        }
        crate_start -= 1;
    }

    Some((matcher_prefix, crate_start))
}

/// Splits the path before the crate directory, if it belongs to the crate of the
/// matcher.
fn split_rootcause_path(
    path: &str,
    crate_name: &'static str,
    matcher: Option<(&str, usize)>,
) -> Option<(&'static str, FramePrefix)> {
    let (src_directory, crate_start) = matcher?;
    if !path.starts_with(src_directory) {
        return None;
    }
    Some((
        crate_name,
        FramePrefix {
            prefix_kind: "ROOTCAUSE",
            // Without the separator, if there is one
            prefix: path[..crate_start.saturating_sub(1)].to_string(),
            suffix: path[crate_start..].to_string(),
        },
    ))
}

const ROOTCAUSE_BACKTRACE_MATCHER: Option<(&str, usize)> =
    get_rootcause_backtrace_matcher(Location::caller().file());
const ROOTCAUSE_MATCHER: Option<(&str, usize)> =
    get_rootcause_backtrace_matcher(rootcause::__private::ROOTCAUSE_LOCATION.file());

impl Backtrace {
    /// Captures a backtrace of the current thread.
    ///
    /// Returns `None` if no frame has a known name and source file. This is
    /// normally the case in a [release build](self#release-builds) without
    /// debug information. The environment variables have no effect.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause_backtrace::{Backtrace, BacktraceFilter};
    ///
    /// if let Some(backtrace) = Backtrace::capture(&BacktraceFilter::DEFAULT) {
    ///     println!("{} frames were left out", backtrace.total_omitted_frames);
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
/// - `^/cargo/registry/{registry id}/{crate}-{version}/src/…`, which is what
///   Cargo's `trim-paths` replaces the first one with. The registry id is opaque.
///   Cargo does not guarantee this format, so it may change.
fn match_cargo_registry_path(path: &str) -> Option<(&str, usize)> {
    // `CARGO_HOME` can be `/cargo`, so the first form can also start with
    // `/cargo/registry/`
    match_untrimmed_registry_path(path).or_else(|| match_trimmed_registry_path(path))
}

fn match_trimmed_registry_path(path: &str) -> Option<(&str, usize)> {
    let after_registry = path.strip_prefix("/cargo/registry/")?;
    let (_, after_id) = after_registry.split_once('/')?;
    let crate_name = match_crate_directory(after_id)?;
    Some((crate_name, path.len() - after_id.len()))
}

fn match_untrimmed_registry_path(path: &str) -> Option<(&str, usize)> {
    let (_, after_registry) = path.split_once("/registry/src/")?;

    // Consume the "{index}-{16-hex-char}" directory component.
    let (index_hash, after_index) = after_registry.split_once('/')?;
    let (_, hash) = index_hash.rsplit_once('-')?;
    if hash.len() != 16 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }

    let crate_name = match_crate_directory(after_index)?;
    Some((crate_name, path.len() - after_index.len()))
}

/// Returns the crate name of a path of the form `{crate}-{version}/src/…`.
fn match_crate_directory(path: &str) -> Option<&str> {
    let (crate_version, _) = path.split_once("/src/")?;

    // create names + version numbers can be really silly. However crate names can't contain dots
    // So find the first dot and split (crate-name-0.1.0-alpha into crate-name-0)
    // Then right split on dash (crate-name-0 to crate-name)
    let (crate_name, _) = crate_version.split_once('.')?;
    let (crate_name, _) = crate_name.rsplit_once('-')?;

    Some(crate_name)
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
        } else if let Some((crate_name, split_path)) =
            split_rootcause_path(&path_str, "rootcause", ROOTCAUSE_MATCHER).or_else(|| {
                split_rootcause_path(
                    &path_str,
                    "rootcause-backtrace",
                    ROOTCAUSE_BACKTRACE_MATCHER,
                )
            })
        {
            Self {
                raw_path: path.to_str_lossy().into_owned(),
                split_path: Some(split_path),
                crate_name: Some(Cow::Borrowed(crate_name)),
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

/// Adds a [`Backtrace`] to a report, or to the report in a `Result`.
///
/// The backtrace is captured when you call one of these methods. If you call
/// them on the `Result` of a function, the calls inside that function are not
/// included. Backtraces are captured even if `RUST_BACKTRACE=0` is set.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
pub trait BacktraceExt: Sized {
    /// Attaches a backtrace.
    ///
    /// The [environment variables](self#environment-variables)
    /// `RUST_BACKTRACE=full` and `ROOTCAUSE_BACKTRACE=full_paths` also apply
    /// here. See the [crate documentation](self) for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    fn attach_backtrace(self) -> Self {
        self.attach_backtrace_with_filter(&BacktraceCollector::new_from_env().filter)
    }

    /// Attaches a backtrace with the given filter.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::prelude::*;
    /// use rootcause_backtrace::{BacktraceExt, BacktraceFilter};
    ///
    /// let mut filter = BacktraceFilter::DEFAULT;
    /// filter.show_full_path = true;
    /// let report: Report = report!("Unknown color").attach_backtrace_with_filter(&filter);
    /// # assert!(report.to_string().contains("Backtrace"));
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

    // ── get_rootcause_backtrace_matcher ───────────────────────────────────────

    #[test]
    fn rootcause_matcher() {
        for (file, matcher, crate_dir) in [
            (
                "/cargo/deps/rootcause-1.0.0/src/lib.rs",
                "/cargo/deps/rootcause-1.0.0/src",
                "rootcause-1.0.0/src",
            ),
            (
                "rootcause-backtrace/src/lib.rs",
                "rootcause-backtrace/src",
                "rootcause-backtrace/src",
            ),
            (
                r"C:\code\rootcause\src\lib.rs",
                r"C:\code\rootcause\src",
                r"rootcause\src",
            ),
            (
                r"/cargo/deps/rootcause-1.0.0\src\lib.rs",
                r"/cargo/deps/rootcause-1.0.0\src",
                r"rootcause-1.0.0\src",
            ),
        ] {
            let (prefix, crate_start) = get_rootcause_backtrace_matcher(file).unwrap();
            assert_eq!(prefix, matcher);
            assert_eq!(&prefix[crate_start..], crate_dir);
        }
    }

    #[test]
    fn rootcause_path_is_split() {
        for (lib, path, prefix, suffix) in [
            (
                "/cargo/deps/rootcause-1.0.0/src/lib.rs",
                "/cargo/deps/rootcause-1.0.0/src/hooks/mod.rs",
                "/cargo/deps",
                "rootcause-1.0.0/src/hooks/mod.rs",
            ),
            (
                "rootcause/src/lib.rs",
                "rootcause/src/hooks/mod.rs",
                "",
                "rootcause/src/hooks/mod.rs",
            ),
        ] {
            let matcher = get_rootcause_backtrace_matcher(lib);
            let (crate_name, split) = split_rootcause_path(path, "rootcause", matcher).unwrap();
            assert_eq!(crate_name, "rootcause");
            assert_eq!(split.prefix, prefix);
            assert_eq!(split.suffix, suffix);
            assert!(split_rootcause_path("/app/src/main.rs", "rootcause", matcher).is_none());
        }
    }

    #[test]
    fn own_path_is_recognized() {
        // The path is only `src/lib.rs` if the tests run in the package directory
        if ROOTCAUSE_BACKTRACE_MATCHER.is_some() {
            let path = BytesOrWideString::Bytes(file!().as_bytes());
            let crate_name = FramePath::new(path).crate_name;
            assert_eq!(crate_name.as_deref(), Some("rootcause-backtrace"));
        }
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
    fn cargo_path_trimmed() {
        let path = "/cargo/registry/25cdd57fae9f0462/tokio-util-0.7.13/src/lib.rs";
        let (name, pos) = match_cargo_registry_path(path).unwrap();
        assert_eq!(name, "tokio-util");
        assert_eq!(&path[pos..], "tokio-util-0.7.13/src/lib.rs");
    }

    #[test]
    fn cargo_path_untrimmed_in_cargo_directory() {
        let path = "/cargo/registry/src/index.crates.io-1949cf8c6b5b557f/serde-1.0.210/src/lib.rs";
        let (name, pos) = match_cargo_registry_path(path).unwrap();
        assert_eq!(name, "serde");
        assert_eq!(&path[pos..], "serde-1.0.210/src/lib.rs");
    }

    #[test]
    fn crate_directory_with_dots_and_nested_src() {
        assert_eq!(match_crate_directory("a-1.0.0/src/x/src/b.rs"), Some("a"));
        assert_eq!(
            match_crate_directory("a-1.0.0-alpha.1/src/lib.rs"),
            Some("a")
        );
    }

    #[test]
    fn cargo_path_trimmed_only_at_the_start() {
        let path = "/home/user/cargo/registry/25cdd57fae9f0462/a-1.0.0/src/lib.rs";
        assert!(match_cargo_registry_path(path).is_none());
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

/// Compiles and runs the examples in the README.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
