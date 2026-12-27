//! The hook that adds the source location to each report.
//!
//! The location is an ordinary attachment of type [`Location`], so you can also
//! read it from a report:
//!
//! ```
//! use rootcause::{hooks::builtin_hooks::location::Location, prelude::*};
//!
//! let report: Report = report!("Unexpected token");
//! let line = line!() - 1;
//!
//! let location: Option<&Location> = report
//!     .attachments()
//!     .iter()
//!     .find_map(|attachment| attachment.downcast_inner::<Location>());
//! assert_eq!(location.unwrap().line, line);
//! ```

use core::fmt;

use rootcause_internals::handlers::{AttachmentFormattingStyle, AttachmentHandler};

use crate::hooks::report_creation::AttachmentCollector;

/// The source location where a report was created.
///
/// The [`Display`](fmt::Display) implementation uses the format `file:line`.
/// See the [module documentation](self) for how to get it from a report.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Location {
    /// The path of the source file, as returned by [`core::panic::Location::file`].
    pub file: &'static str,
    /// The line number, starting from 1.
    pub line: u32,
}

impl Location {
    /// Returns the location of the caller.
    ///
    /// Like [`core::panic::Location::caller`], this returns the location of the
    /// outermost caller if the calling functions are `#[track_caller]`.
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::hooks::builtin_hooks::location::Location;
    ///
    /// #[track_caller]
    /// fn where_am_i() -> Location {
    ///     Location::caller()
    /// }
    ///
    /// let location: Location = where_am_i();
    /// assert_eq!(location.line, line!() - 1);
    /// ```
    #[track_caller]
    pub const fn caller() -> Self {
        let location = core::panic::Location::caller();
        Location {
            file: location.file(),
            line: location.line(),
        }
    }
}

/// Formats the location as `file:line`.
impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.file, self.line)
    }
}

/// The handler for [`Location`] attachments, which formats them as `file:line`.
///
/// The attachments have priority 20, so they come before most other attachments.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Copy, Clone)]
pub struct LocationHandler;
impl AttachmentHandler<Location> for LocationHandler {
    fn display(value: &Location, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        fmt::Display::fmt(value, formatter)
    }

    fn debug(value: &Location, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        fmt::Display::fmt(value, formatter)
    }

    fn preferred_formatting_style(
        _value: &Location,
        _report_formatting_function: rootcause_internals::handlers::FormattingFunction,
    ) -> AttachmentFormattingStyle {
        AttachmentFormattingStyle::new(rootcause_internals::handlers::FormattingFunction::Display)
            .with_priority(20)
    }
}

/// The collector that adds a [`Location`] to each report.
///
/// [`Hooks::new`](crate::hooks::Hooks::new) already includes it. Adding it again
/// would show each location twice.
///
/// Use it with
/// [`Hooks::new_without_locations`](crate::hooks::Hooks::new_without_locations) to
/// run other hooks before it. This changes the order of the attachments in the
/// report. The formatted output still shows the location first, because of its
/// priority.
///
/// # Examples
///
/// ```
/// use rootcause::{
///     hooks::{
///         Hooks,
///         builtin_hooks::location::{Location, LocationHook},
///     },
///     prelude::*,
/// };
///
/// Hooks::new_without_locations()
///     .attachment_collector(|| "version: 1.4.2")
///     .attachment_collector(LocationHook)
///     .install()
///     .expect("hooks are already installed");
///
/// let report: Report = report!("Plugin failed to load");
/// let second = report.attachments().get(1).unwrap();
/// assert!(second.downcast_inner::<Location>().is_some());
/// ```
#[derive(Copy, Clone)]
pub struct LocationHook;

impl AttachmentCollector<Location> for LocationHook {
    type Handler = LocationHandler;

    fn collect(&self) -> Location {
        Location::caller()
    }
}
