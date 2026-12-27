//! Hooks that change how attachments of a type are formatted.
//!
//! An [`AttachmentFormatterHook`] applies to all attachments of one type, in all
//! reports. It can change:
//!
//! - the text of the attachment
//! - the [placement](crate::handlers::AttachmentFormattingPlacement): inline,
//!   below a header, in an appendix, only counted (`Opaque`), or left out
//!   (`Hidden`)
//! - the priority, which decides the order of the attachments
//!
//! The hook only affects formatting. The attachment itself is not changed, so code
//! that inspects the report can still read it.
//!
//! To hide sensitive values, give them their own type, as in the example on
//! [`AttachmentFormatterHook`]. The hook does not find an API key that is a
//! part of a `String` or of an error message.
//!
//! To change a single attachment, use [`attach_custom`] with a
//! [handler](crate::handlers) instead. If there is both a handler and a hook, the
//! hook is used.
//!
//! # Example: moving attachments to an appendix
//!
//! ```
//! use rootcause::{
//!     handlers::{AttachmentFormattingPlacement, AttachmentFormattingStyle, FormattingFunction},
//!     hooks::{Hooks, attachment_formatter::AttachmentFormatterHook},
//!     prelude::*,
//!     report_attachment::ReportAttachmentRef,
//! };
//!
//! #[derive(Debug, derive_more::Display)]
//! struct ServerLog(String);
//!
//! struct InAppendix;
//!
//! impl AttachmentFormatterHook<ServerLog> for InAppendix {
//!     fn preferred_formatting_style(
//!         &self,
//!         _attachment: ReportAttachmentRef<'_, ServerLog>,
//!         _report_formatting_function: FormattingFunction,
//!     ) -> AttachmentFormattingStyle {
//!         AttachmentFormattingStyle::new(FormattingFunction::Display).with_placement(
//!             AttachmentFormattingPlacement::Appendix {
//!                 appendix_name: "Server log",
//!             },
//!         )
//!     }
//! }
//!
//! Hooks::new()
//!     .attachment_formatter::<ServerLog, _>(InAppendix)
//!     .install()
//!     .expect("hooks are already installed");
//!
//! let log = ServerLog("12:00 started\n12:01 out of memory".to_string());
//! let report: Report = report!("Server crashed").attach(log);
//! println!("{report}");
//! # let output = report.to_string();
//! # assert!(output.contains("╰ See Server log #1 below"));
//! # assert!(output.contains(" Server log #1\n\n 12:00 started\n 12:01 out of memory\n"));
//! ```
//!
//! This prints:
//!
//! ```text
//!  ● Server crashed
//!  ├ src/main.rs:35
//!  ╰ See Server log #1 below
//!
//! ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
//!  Server log #1
//!
//!  12:00 started
//!  12:01 out of memory
//!
//! ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
//! ```
//!
//! [`attach_custom`]: crate::Report::attach_custom

use alloc::{boxed::Box, fmt};
use core::{any::TypeId, marker::PhantomData};

use hashbrown::HashMap;
use rootcause_internals::handlers::{AttachmentFormattingStyle, FormattingFunction};

use crate::{
    ReportRef,
    hooks::{HookData, use_hooks},
    markers::{Dynamic, Local, Uncloneable},
    report_attachment::ReportAttachmentRef,
};

#[derive(Default)]
pub(crate) struct HookMap {
    /// # Safety Invariant
    ///
    /// The hook stored under `TypeId::of::<A>()` is guaranteed to be an
    /// instance of the type `Hook<A, H>`.
    map: HashMap<TypeId, Box<dyn StoredHook>, rustc_hash::FxBuildHasher>,
}

impl core::fmt::Debug for HookMap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.map.values().fmt(f)
    }
}

impl HookMap {
    /// Retrieves the formatter hook for the specified attachment
    /// type.
    ///
    /// The returned hook is guaranteed to be an instance of type `Hook<A, H>`,
    /// where `TypeId::of::<A>() == type_id`.
    fn get(&self, type_id: TypeId) -> Option<&dyn StoredHook> {
        Some(&**self.map.get(&type_id)?)
    }

    pub(crate) fn insert<A, H>(&mut self, hook: H)
    where
        A: Sized + 'static,
        H: AttachmentFormatterHook<A>,
    {
        let hook: Hook<A, H> = Hook {
            hook,
            _hooked_type: PhantomData,
        };
        let hook: Box<Hook<A, H>> = Box::new(hook);
        // We must uphold the safety invariant of HookMap.
        //
        // The safety invariant requires that the hook stored under
        // `TypeId::of::<A>()` is always of type `Hook<A, H>`.
        //
        // However this is exactly what we are doing here,
        // so the invariant is upheld.
        self.map.insert(TypeId::of::<A>(), hook);
    }
}

struct Hook<A, H>
where
    A: 'static,
{
    hook: H,
    _hooked_type: PhantomData<fn(A) -> A>,
}

impl<A, H> core::fmt::Debug for Hook<A, H>
where
    A: 'static,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "AttachmentFormattingHook<{}, {}>",
            core::any::type_name::<A>(),
            core::any::type_name::<H>(),
        )
    }
}

/// The report that contains the attachment that is being formatted.
///
/// An [`AttachmentFormatterHook`] gets this if the attachment is formatted as a
/// part of a report. It gets `None` if the attachment is formatted on its own,
/// with [`ReportAttachmentRef::format_inner`]. A custom report formatter passes
/// it with [`ReportAttachmentRef::format_inner_with_parent`].
///
/// # Examples
///
/// Numbering the attachments of a report:
///
/// ```
/// use std::fmt;
///
/// use rootcause::{
///     hooks::{
///         Hooks,
///         attachment_formatter::{AttachmentFormatterHook, AttachmentParent},
///     },
///     prelude::*,
///     report_attachment::ReportAttachmentRef,
/// };
///
/// struct Numbered;
///
/// impl AttachmentFormatterHook<&'static str> for Numbered {
///     fn display(
///         &self,
///         attachment: ReportAttachmentRef<'_, &'static str>,
///         parent: Option<AttachmentParent<'_>>,
///         f: &mut fmt::Formatter<'_>,
///     ) -> fmt::Result {
///         if let Some(parent) = parent {
///             let count = parent.report.attachments().len();
///             write!(f, "[{} of {count}] ", parent.attachment_index + 1)?;
///         }
///         write!(f, "{}", attachment.inner())
///     }
/// }
///
/// Hooks::new_without_locations()
///     .attachment_formatter::<&'static str, _>(Numbered)
///     .install()
///     .expect("hooks are already installed");
///
/// let report: Report = report!("Failed to open the database").attach("host: db1").attach("port: 5432");
/// assert!(report.to_string().contains("[2 of 2] port: 5432"));
///
/// let attachment = report.attachments().get(1).unwrap();
/// assert_eq!(attachment.format_inner().to_string(), "port: 5432");
/// ```
#[derive(Copy, Clone, Debug)]
#[non_exhaustive]
pub struct AttachmentParent<'a> {
    /// The report that contains the attachment.
    pub report: ReportRef<'a, Dynamic, Uncloneable, Local>,
    /// The index of the attachment in
    /// [`report.attachments()`](ReportRef::attachments).
    ///
    /// This is not affected by the order in which the attachments are displayed.
    pub attachment_index: usize,
}

impl<'a> AttachmentParent<'a> {
    /// Creates a new [`AttachmentParent`].
    ///
    /// This is needed when implementing a
    /// [`ReportFormatter`](crate::hooks::report_formatter::ReportFormatter) that
    /// uses [`ReportAttachmentRef::format_inner_with_parent`].
    ///
    /// # Examples
    ///
    /// ```
    /// use rootcause::{hooks::attachment_formatter::AttachmentParent, prelude::*};
    ///
    /// let report: Report = report!("outer").attach("first").attach("second");
    /// let report = report.as_ref().into_uncloneable().into_local();
    ///
    /// let index = report.attachments().len() - 1;
    /// let attachment = report.attachments().get(index).unwrap();
    /// let parent = AttachmentParent::new(report, index);
    /// assert_eq!(
    ///     attachment.format_inner_with_parent(parent).to_string(),
    ///     "second"
    /// );
    /// ```
    pub const fn new(
        report: ReportRef<'a, Dynamic, Uncloneable, Local>,
        attachment_index: usize,
    ) -> Self {
        Self {
            report,
            attachment_index,
        }
    }
}

/// Trait for untyped attachment formatter hooks.
///
/// This trait is guaranteed to only be implemented for [`Hook<A, H>`].
trait StoredHook: 'static + Send + Sync + core::fmt::Debug {
    /// Formats the attachment using Display formatting.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The type `A` stored in the attachment matches the `A` from type
    ///    `Hook<A, H>` this is implemented for.
    unsafe fn display(
        &self,
        attachment: ReportAttachmentRef<'_, Dynamic>,
        attachment_parent: Option<AttachmentParent<'_>>,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result;

    /// Formats the attachment using Debug formatting.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The type `A` stored in the attachment matches the `A` from type
    ///    `Hook<A, H>` this is implemented for.
    unsafe fn debug(
        &self,
        attachment: ReportAttachmentRef<'_, Dynamic>,
        attachment_parent: Option<AttachmentParent<'_>>,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result;

    /// Determines the preferred formatting style for this attachment.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The type `A` stored in the attachment matches the `A` from type
    ///    `Hook<A, H>` this is implemented for.
    unsafe fn preferred_formatting_style(
        &self,
        attachment: ReportAttachmentRef<'_, Dynamic>,
        report_formatting_function: FormattingFunction,
    ) -> AttachmentFormattingStyle;
}

/// A hook that changes how attachments of type `A` are formatted.
///
/// All methods are optional. A method that you do not implement uses the handler of
/// the attachment.
///
/// The default report formatter calls [`display`](Self::display) for `{}` and
/// [`debug`](Self::debug) for `{:?}`, unless
/// [`preferred_formatting_style`](Self::preferred_formatting_style) chooses
/// otherwise. Code that formats the attachment directly, for example with
/// [`format_inner`], does not use the preferred style. To hide a sensitive value,
/// implement both `display` and `debug`.
///
/// To include the original text in the output, use [`format_inner_unhooked`].
/// [`format_inner`] would call the same hook again, which causes infinite
/// recursion.
///
/// [`format_inner`]: ReportAttachmentRef::format_inner
/// [`format_inner_unhooked`]: ReportAttachmentRef::format_inner_unhooked
///
/// # Examples
///
/// ```
/// use std::fmt;
///
/// use rootcause::{
///     hooks::{
///         Hooks,
///         attachment_formatter::{AttachmentFormatterHook, AttachmentParent},
///     },
///     prelude::*,
///     report_attachment::ReportAttachmentRef,
/// };
///
/// #[derive(Debug)]
/// struct ApiKey(String);
///
/// struct Redacted;
///
/// impl AttachmentFormatterHook<ApiKey> for Redacted {
///     fn display(
///         &self,
///         _attachment: ReportAttachmentRef<'_, ApiKey>,
///         _parent: Option<AttachmentParent<'_>>,
///         f: &mut fmt::Formatter<'_>,
///     ) -> fmt::Result {
///         write!(f, "API key: <redacted>")
///     }
///
///     // Without this, `{:?}` would print the key
///     fn debug(
///         &self,
///         attachment: ReportAttachmentRef<'_, ApiKey>,
///         parent: Option<AttachmentParent<'_>>,
///         f: &mut fmt::Formatter<'_>,
///     ) -> fmt::Result {
///         self.display(attachment, parent, f)
///     }
/// }
///
/// Hooks::new()
///     .attachment_formatter::<ApiKey, _>(Redacted)
///     .install()
///     .expect("hooks are already installed");
///
/// let key = ApiKey("abcd1234".to_string());
/// let report: Report = report!("Access denied").attach_custom::<handlers::Debug, _>(key);
/// assert!(format!("{report}").contains("API key: <redacted>"));
/// assert!(format!("{report:?}").contains("API key: <redacted>"));
/// ```
pub trait AttachmentFormatterHook<A>: 'static + Send + Sync {
    /// Formats the attachment as [`Display`](core::fmt::Display).
    ///
    /// See [`AttachmentParent`] for when `attachment_parent` is `None`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    fn display(
        &self,
        attachment: ReportAttachmentRef<'_, A>,
        attachment_parent: Option<AttachmentParent<'_>>,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        let _ = attachment_parent;
        fmt::Display::fmt(&attachment.format_inner_unhooked(), formatter)
    }

    /// Formats the attachment as [`Debug`](core::fmt::Debug).
    ///
    /// See [`AttachmentParent`] for when `attachment_parent` is `None`.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    fn debug(
        &self,
        attachment: ReportAttachmentRef<'_, A>,
        attachment_parent: Option<AttachmentParent<'_>>,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        let _ = attachment_parent;
        fmt::Debug::fmt(&attachment.format_inner_unhooked(), formatter)
    }

    /// Chooses the placement and priority of the attachment, and whether
    /// [`display`](Self::display) or [`debug`](Self::debug) formats it.
    ///
    /// `report_formatting_function` is [`FormattingFunction::Display`] if the
    /// report is formatted with `{}`, and [`FormattingFunction::Debug`] if it
    /// is formatted with `{:?}`. For example, you can use it to only show an
    /// attachment with `{:?}`.
    ///
    /// Attachments with a higher priority come first. Most attachments have
    /// priority 0, and the source location has priority 20. See the [module
    /// documentation](self) for an example.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    fn preferred_formatting_style(
        &self,
        attachment: ReportAttachmentRef<'_, A>,
        report_formatting_function: FormattingFunction,
    ) -> AttachmentFormattingStyle {
        attachment.preferred_formatting_style_unhooked(report_formatting_function)
    }
}

impl<A, H> StoredHook for Hook<A, H>
where
    H: AttachmentFormatterHook<A>,
{
    unsafe fn display(
        &self,
        attachment: ReportAttachmentRef<'_, Dynamic>,
        attachment_parent: Option<AttachmentParent<'_>>,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        // SAFETY:
        // 1. Guaranteed by the caller
        let attachment = unsafe { attachment.downcast_attachment_unchecked::<A>() };
        self.hook.display(attachment, attachment_parent, formatter)
    }

    unsafe fn debug(
        &self,
        attachment: ReportAttachmentRef<'_, Dynamic>,
        attachment_parent: Option<AttachmentParent<'_>>,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        // SAFETY:
        // 1. Guaranteed by the caller
        let attachment = unsafe { attachment.downcast_attachment_unchecked::<A>() };
        self.hook.debug(attachment, attachment_parent, formatter)
    }

    unsafe fn preferred_formatting_style(
        &self,
        attachment: ReportAttachmentRef<'_, Dynamic>,
        report_formatting_function: FormattingFunction,
    ) -> AttachmentFormattingStyle {
        // SAFETY:
        // 1. Guaranteed by the caller
        let attachment = unsafe { attachment.downcast_attachment_unchecked::<A>() };
        self.hook
            .preferred_formatting_style(attachment, report_formatting_function)
    }
}

pub(crate) fn display_attachment(
    attachment: ReportAttachmentRef<'_, Dynamic>,
    attachment_parent: Option<AttachmentParent<'_>>,
    formatter: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    use_hooks(|hook_data: Option<&HookData>| {
        if let Some(hook_data) = hook_data {
            let attachment_formatters: &HookMap = &hook_data.attachment_formatters;

            if let Some(hook) = attachment_formatters.get(attachment.inner_type_id()) {
                // SAFETY:
                // 1. The call to `get` guarantees that the returned hook is of type `Hook<A,
                //    H>`, and `TypeId::of<A>() == attachment.inner_type_id()`. Therefore the
                //    type `A` stored in the attachment matches the `A` from type `Hook<A, H>`.
                unsafe {
                    // @add-unsafe-context: StoredHook
                    return hook.display(attachment, attachment_parent, formatter);
                }
            }
        }
        fmt::Display::fmt(&attachment.format_inner_unhooked(), formatter)
    })
}

pub(crate) fn debug_attachment(
    attachment: ReportAttachmentRef<'_, Dynamic>,
    attachment_parent: Option<AttachmentParent<'_>>,
    formatter: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    use_hooks(|hook_data: Option<&HookData>| {
        if let Some(hook_data) = hook_data {
            let attachment_formatters: &HookMap = &hook_data.attachment_formatters;

            if let Some(hook) = attachment_formatters.get(attachment.inner_type_id()) {
                // SAFETY:
                // 1. The call to `get` guarantees that the returned hook is of type `Hook<A,
                //    H>`, and `TypeId::of<A>() == attachment.inner_type_id()`. Therefore the
                //    type `A` stored in the attachment matches the `A` from type `Hook<A, H>`.
                unsafe {
                    // @add-unsafe-context: StoredHook
                    return hook.debug(attachment, attachment_parent, formatter);
                }
            }
        }
        fmt::Debug::fmt(&attachment.format_inner_unhooked(), formatter)
    })
}

pub(crate) fn get_preferred_formatting_style(
    attachment: ReportAttachmentRef<'_, Dynamic>,
    report_formatting_function: FormattingFunction,
) -> AttachmentFormattingStyle {
    use_hooks(|hook_data: Option<&HookData>| {
        if let Some(hook_data) = hook_data {
            let attachment_formatters: &HookMap = &hook_data.attachment_formatters;

            if let Some(hook) = attachment_formatters.get(attachment.inner_type_id()) {
                // SAFETY:
                // 1. The call to `get` guarantees that the returned hook is of type `Hook<A,
                //    H>`, and `TypeId::of<A>() == attachment.inner_type_id()`. Therefore the
                //    type `A` stored in the attachment matches the `A` from type `Hook<A, H>`.
                unsafe {
                    return hook.preferred_formatting_style(attachment, report_formatting_function);
                }
            }
        }
        attachment.preferred_formatting_style_unhooked(report_formatting_function)
    })
}
