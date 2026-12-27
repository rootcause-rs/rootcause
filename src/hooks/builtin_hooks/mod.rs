//! The hooks that are active by default.
//!
//! - [`location`] adds the source location to each report. Use
//!   [`Hooks::new_without_locations`] to turn it off.
//! - [`report_formatter`] has the default formatter and its styles. Use
//!   [`Hooks::report_formatter`] to choose another one.
//!
//! [`Hooks::new_without_locations`]: crate::hooks::Hooks::new_without_locations
//! [`Hooks::report_formatter`]: crate::hooks::Hooks::report_formatter

pub mod location;
pub mod report_formatter;
