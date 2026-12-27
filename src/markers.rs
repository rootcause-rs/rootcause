//! The type parameters of reports and attachments.
//!
//! [`Report<C, O, T>`](crate::Report) has a parameter for its context, its
//! ownership and its thread safety. The types in this module are used for those
//! parameters. They only exist at compile time.
//!
//! A report can be converted to other parameters, for example with
//! [`Report::into_dynamic`](crate::Report::into_dynamic). See
//! [`Report`](crate::Report#conversions) for a list of the conversions.
//!
//! # Context
//!
//! The first parameter is the type of the context at the root of the report. The
//! children always have the context type [`Dynamic`].
//!
//! - [`Dynamic`] (default): The type is not known at compile time. One function
//!   can return many types of errors, and the caller can use
//!   [`downcast_current_context`] to check for a specific one.
//! - Any other type: The caller can access the context directly with
//!   [`current_context`]. This is a good choice if the caller is expected to
//!   handle the error.
//!
//! # Ownership
//!
//! The second parameter decides whether a report can be modified or cloned. Start
//! with the default, and use
//! [`Report::into_cloneable`](crate::Report::into_cloneable) when you need the same
//! report in several places.
//!
//! | Marker                | Can be modified | Can be cloned |
//! | --------------------- | --------------- | ------------- |
//! | [`Mutable`] (default) | ✅              | ❌            |
//! | [`Cloneable`]         | ❌              | ✅            |
//!
//! The children of a report are always [`Cloneable`], so only the root of a
//! [`Mutable`] report can be modified.
//!
//! Cloning a [`Cloneable`] report only increments a reference count. Adding a new
//! context with [`Report::context`](crate::Report::context) is possible for both,
//! because it creates a new root and does not modify the existing report.
//!
//! A [`ReportRef`](crate::ReportRef) is either [`Cloneable`] or [`Uncloneable`]. A
//! [`ReportMut`] does not have this parameter.
//!
//! # Thread safety
//!
//! The third parameter decides which types the report can contain:
//!
//! - [`SendSync`] (default): All contexts and attachments must be `Send + Sync`.
//!   The report is also `Send + Sync`.
//! - [`Local`]: The report can contain any `'static` type, such as an [`Rc`]. It is
//!   not `Send` or `Sync`.
//!
//! The [`report!`](crate::report!) macro creates a [`Local`] report if the context
//! is not `Send + Sync`. In other cases, use
//! [`Report::into_local`](crate::Report::into_local) or the `local_*` methods of
//! [`ResultExt`](crate::prelude::ResultExt).
//!
//! # Examples
//!
//! You need to write the markers when you store a report that does not use the
//! defaults:
//!
//! ```
//! use rootcause::{
//!     markers::{Cloneable, Dynamic},
//!     prelude::*,
//! };
//!
//! /// Connects once, and returns the same error every time after a failure.
//! #[derive(Default)]
//! struct Client {
//!     failure: Option<Report<Dynamic, Cloneable>>,
//! }
//!
//! impl Client {
//!     fn connect(&mut self) -> Result<(), Report<Dynamic, Cloneable>> {
//!         let failure = self
//!             .failure
//!             .get_or_insert_with(|| report!("Invalid certificate").into_cloneable());
//!         Err(failure.clone())
//!     }
//! }
//!
//! let mut client = Client::default();
//! let first: Report<Dynamic, Cloneable> = client.connect().unwrap_err();
//! let second: Report<Dynamic, Cloneable> = client.connect().unwrap_err();
//! // The stored report and the two clones
//! assert_eq!(first.strong_count(), 3);
//! ```
//!
//! [`current_context`]: crate::Report::current_context
//! [`downcast_current_context`]: crate::Report::downcast_current_context
//! [`Rc`]: alloc::rc::Rc

use crate::ReportMut;

/// The context type of a report whose context type is not known at compile time.
///
/// This type cannot be created. The report still contains the original context,
/// which you can access with
/// [`Report::downcast_current_context`](crate::Report::downcast_current_context).
///
/// # Examples
///
/// ```
/// use rootcause::prelude::*;
///
/// // Returns two types of errors: `Utf8Error` and `ParseFloatError`
/// fn parse_price(bytes: &[u8]) -> Result<f64, Report> {
///     let text: &str = std::str::from_utf8(bytes)?;
///     let price: f64 = text.parse()?;
///     Ok(price)
/// }
///
/// let report: Report = parse_price(&[0xff]).unwrap_err();
/// assert!(report.downcast_current_context::<std::str::Utf8Error>().is_some());
/// ```
pub struct Dynamic {
    /// This field ensures [`Dynamic`] is an unsized type.
    ///
    /// Since the [`Dynamic`] type itself is never instantiated, the choice
    /// of an unsized type here is purely to enforce that property at the type
    /// level.
    _phantom_unsized: [()],
}

/// The ownership of a [`Report`](crate::Report) that has a single owner.
///
/// The report can be modified, but not cloned. See the [module
/// documentation](self#ownership) for a comparison with [`Cloneable`].
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Hash)]
pub struct Mutable;

/// The ownership of a [`Report`](crate::Report) that can have several owners.
///
/// The report can be cloned, but not modified. See the [module
/// documentation](self#ownership) for a comparison with [`Mutable`].
///
/// A [`ReportRef`](crate::ReportRef) with this marker can be converted to an owned
/// report with [`ReportRef::clone_arc`](crate::ReportRef::clone_arc).
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Hash)]
pub struct Cloneable;

/// The ownership of a [`ReportRef`](crate::ReportRef) that cannot be converted to
/// an owned report.
///
/// This is the ownership of references to a [`Mutable`] report. Use it for the
/// parameters of functions that should accept references with either ownership. A
/// [`Cloneable`] reference can be converted with
/// [`ReportRef::into_uncloneable`](crate::ReportRef::into_uncloneable).
///
/// The [`ReportRef`](crate::ReportRef) itself is always `Copy`.
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Hash)]
pub struct Uncloneable;

/// The thread safety of reports and attachments that are `Send + Sync`.
///
/// See the [module documentation](self#thread-safety) for a comparison with
/// [`Local`].
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Hash)]
pub struct SendSync;

/// The thread safety of reports and attachments that can contain any type.
///
/// They are not `Send` or `Sync`. See the [module
/// documentation](self#thread-safety) for a comparison with [`SendSync`].
#[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Hash)]
pub struct Local;

mod sealed_report_ownership_marker {
    use super::*;

    pub trait Sealed: 'static {}

    impl Sealed for Mutable {}
    impl Sealed for Cloneable {}
}

mod sealed_object_marker {
    pub trait Sealed: 'static {}

    impl<C: Sized + 'static> Sealed for C {}
}

/// The ownership of a [`Report`](crate::Report), which is [`Mutable`] or
/// [`Cloneable`].
///
/// Some methods, such as [`Report::as_ref`](crate::Report::as_ref), require this
/// bound in generic code. You cannot implement the trait for other types.
///
/// # Examples
///
/// ```
/// use rootcause::{
///     markers::{Dynamic, ReportOwnershipMarker},
///     prelude::*,
/// };
///
/// fn count_reports<O: ReportOwnershipMarker>(report: &Report<Dynamic, O>) -> usize {
///     report.iter_reports().count()
/// }
///
/// let report: Report = report!("Invalid signature").context("Login failed").into_dynamic();
/// assert_eq!(count_reports(&report), 2);
/// assert_eq!(count_reports(&report.into_cloneable()), 2);
/// ```
pub trait ReportOwnershipMarker: sealed_report_ownership_marker::Sealed {
    /// The ownership of the [`ReportRef`](crate::ReportRef) that is returned by
    /// [`Report::as_ref`](crate::Report::as_ref).
    ///
    /// This is [`Uncloneable`] for a [`Mutable`] report, and [`Cloneable`] for a
    /// [`Cloneable`] report.
    type RefMarker;
}
impl ReportOwnershipMarker for Mutable {
    type RefMarker = Uncloneable;
}
impl ReportOwnershipMarker for Cloneable {
    type RefMarker = Cloneable;
}

/// A type that can be a context or attachment in a report with the thread safety
/// `T`.
///
/// - With [`Local`], this is implemented for all types that are `Sized + 'static`.
/// - With [`SendSync`], the type must also be `Send + Sync`.
///
/// Use this as a bound in functions that are generic over the thread safety. You
/// cannot implement the trait yourself.
///
/// # Examples
///
/// ```
/// use rootcause::{
///     markers::{Dynamic, Local, Mutable, ObjectMarkerFor},
///     prelude::*,
/// };
///
/// fn attach_url<T>(report: Report<Dynamic, Mutable, T>, url: &str) -> Report<Dynamic, Mutable, T>
/// where
///     String: ObjectMarkerFor<T>,
/// {
///     report.attach(format!("url: {url}"))
/// }
///
/// let report: Report = attach_url(report!("Page not found"), "https://example.com");
/// assert!(report.to_string().contains("url: https://example.com"));
///
/// let report: Report<_, _, Local> = report!("Page not found").into_local();
/// let report: Report<_, _, Local> = attach_url(report, "https://example.org");
/// assert!(report.to_string().contains("url: https://example.org"));
/// ```
//
// # Safety:
//
// This trait is sealed and cannot be implemented outside of this crate. It is
// guaranteed to only be implemented for the combinations of types and
// thread-safety markers listed above.
pub trait ObjectMarkerFor<T>: sealed_object_marker::Sealed + Sized + 'static {
    /// Runs report creation hooks specific to this thread-safety marker.
    #[doc(hidden)]
    #[track_caller]
    fn run_creation_hooks(report: ReportMut<'_, Dynamic, T>);
}

impl<O: Sized + 'static> ObjectMarkerFor<Local> for O {
    #[inline(always)]
    fn run_creation_hooks(report: ReportMut<'_, Dynamic, Local>) {
        crate::hooks::report_creation::run_creation_hooks_local(report);
    }
}

impl<O: Sized + 'static> ObjectMarkerFor<SendSync> for O
where
    O: Send + Sync,
{
    #[inline(always)]
    fn run_creation_hooks(report: ReportMut<'_, Dynamic, SendSync>) {
        crate::hooks::report_creation::run_creation_hooks_sendsync(report);
    }
}
