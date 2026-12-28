//! Hooks that change how contexts of a type are formatted.
//!
//! A [`ContextFormatterHook`] applies to all contexts of one type, in all reports.
//! This is useful for types from other crates, for example to shorten a long
//! message, or to give a message to a type that only implements
//! [`Debug`](core::fmt::Debug).
//!
//! The hook applies to every context in the tree, and not only to the one at the
//! root. It does not apply to errors that are only available through
//! [`Error::source`](core::error::Error::source).
//!
//! To change a single context, use [`context_custom`] with a
//! [handler](crate::handlers) instead. If there is both a handler and a hook, the
//! hook is used.
//!
//! [`context_custom`]: crate::Report::context_custom

use alloc::{boxed::Box, fmt};
use core::{any::TypeId, marker::PhantomData};

use hashbrown::HashMap;
use rootcause_internals::handlers::{ContextFormattingStyle, FormattingFunction};

use crate::{
    ReportRef,
    hooks::{HookData, use_hooks},
    markers::{Dynamic, Local, Uncloneable},
};

#[derive(Default)]
pub(crate) struct HookMap {
    /// # Safety Invariant
    ///
    /// The hook stored under `TypeId::of::<C>()` is guaranteed to be an
    /// instance of the type `Hook<C, H>`.
    map: HashMap<TypeId, Box<dyn StoredHook>, rustc_hash::FxBuildHasher>,
}

impl core::fmt::Debug for HookMap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.map.values().fmt(f)
    }
}

impl HookMap {
    /// Retrieves the formatter hook for the specified context
    /// type.
    ///
    /// The returned hook is guaranteed to be an instance of type `Hook<C, H>`,
    /// where `TypeId::of::<C>() == type_id`.
    fn get(&self, type_id: TypeId) -> Option<&dyn StoredHook> {
        Some(&**self.map.get(&type_id)?)
    }

    pub(crate) fn insert<C, H>(&mut self, hook: H)
    where
        C: 'static,
        H: ContextFormatterHook<C>,
    {
        let hook: Hook<C, H> = Hook {
            hook,
            _hooked_type: PhantomData,
        };
        let hook: Box<Hook<C, H>> = Box::new(hook);
        // We must uphold the safety invariant of HookMap.
        //
        // The safety invariant requires that the hook stored under
        // `TypeId::of::<C>()` is always of type `Hook<C, H>`.
        //
        // However this is exactly what we are doing here,
        // so the invariant is upheld.
        self.map.insert(TypeId::of::<C>(), hook);
    }
}

struct Hook<C, H>
where
    C: 'static,
{
    hook: H,
    _hooked_type: PhantomData<fn(C) -> C>,
}

impl<C, H> core::fmt::Debug for Hook<C, H>
where
    C: 'static,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ContextFormattingHook<{}, {}>",
            core::any::type_name::<C>(),
            core::any::type_name::<H>(),
        )
    }
}

/// Trait for untyped context formatter hooks.
///
/// This trait is guaranteed to only be implemented for [`Hook<C, H>`].
trait StoredHook: 'static + Send + Sync + core::fmt::Debug {
    /// Formats the context using Display formatting.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The type `C` stored in the context matches the `C` from type `Hook<C,
    ///    H>` this is implemented for.
    unsafe fn display(
        &self,
        report: ReportRef<'_, Dynamic, Uncloneable, Local>,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result;

    /// Formats the context using Debug formatting.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The type `C` stored in the context matches the `C` from type `Hook<C,
    ///    H>` this is implemented for.
    unsafe fn debug(
        &self,
        report: ReportRef<'_, Dynamic, Uncloneable, Local>,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result;

    /// Determines the preferred formatting style for this context.
    ///
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The type `C` stored in the context matches the `C` from type `Hook<C,
    ///    H>` this is implemented for.
    unsafe fn preferred_context_formatting_style(
        &self,
        report: ReportRef<'_, Dynamic, Uncloneable, Local>,
        report_formatting_function: FormattingFunction,
    ) -> ContextFormattingStyle;
}

/// A hook that changes how contexts of type `C` are formatted.
///
/// All methods are optional. A method that you do not implement uses the handler of
/// the context.
/// The exception is the [`source`](core::error::Error::source) of an error, which
/// is only shown if you implement
/// [`preferred_context_formatting_style`](Self::preferred_context_formatting_style).
///
/// A report that is formatted with `{}` normally calls [`display`](Self::display),
/// and `{:?}` calls [`debug`](Self::debug). Implement
/// [`preferred_context_formatting_style`](Self::preferred_context_formatting_style)
/// to choose the method yourself.
///
/// The methods get the whole report, so the message can also include attachments or
/// children. To include the original message, use
/// [`format_current_context_unhooked`](ReportRef::format_current_context_unhooked).
/// Formatting the report, or using
/// [`format_current_context`](ReportRef::format_current_context), would call the
/// same hook again, which causes infinite recursion.
///
/// # Examples
///
/// ```
/// use std::fmt;
///
/// use rootcause::{
///     ReportRef,
///     hooks::{Hooks, context_formatter::ContextFormatterHook},
///     markers::{Local, Uncloneable},
///     prelude::*,
/// };
///
/// // Imagine that this type is from another crate
/// #[derive(Debug)]
/// struct PoolState {
///     connections: usize,
///     waiting: usize,
/// }
///
/// struct PoolStateFormatter;
///
/// impl ContextFormatterHook<PoolState> for PoolStateFormatter {
///     fn display(
///         &self,
///         report: ReportRef<'_, PoolState, Uncloneable, Local>,
///         f: &mut fmt::Formatter<'_>,
///     ) -> fmt::Result {
///         let state: &PoolState = report.current_context();
///         write!(f, "All {} connections are in use", state.connections)
///     }
/// }
///
/// let report: Report<PoolState> = report!(PoolState {
///     connections: 10,
///     waiting: 3,
/// });
/// assert!(report.to_string().contains("Context of type"));
///
/// Hooks::new()
///     .context_formatter::<PoolState, _>(PoolStateFormatter)
///     .install()
///     .expect("hooks are already installed");
/// assert!(report.to_string().contains("All 10 connections are in use"));
/// ```
pub trait ContextFormatterHook<C>: 'static + Send + Sync {
    /// Formats the context as [`Display`](core::fmt::Display).
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    fn display(
        &self,
        report: ReportRef<'_, C, Uncloneable, Local>,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        fmt::Display::fmt(&report.format_current_context_unhooked(), formatter)
    }

    /// Formats the context as [`Debug`](core::fmt::Debug).
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    fn debug(
        &self,
        report: ReportRef<'_, C, Uncloneable, Local>,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        fmt::Debug::fmt(&report.format_current_context_unhooked(), formatter)
    }

    /// Chooses whether [`display`](Self::display) or [`debug`](Self::debug)
    /// formats the context, and whether its
    /// [`source`](core::error::Error::source) errors are shown.
    ///
    /// `report_formatting_function` is [`FormattingFunction::Display`] if the
    /// report is formatted with `{}`, and [`FormattingFunction::Debug`] if it
    /// is formatted with `{:?}`.
    ///
    /// By default, this uses the style of the handler, but does not show the sources,
    /// because they could contain details that the hook is supposed to hide. To show
    /// them, implement this method and return
    /// [`preferred_context_formatting_style_unhooked`](ReportRef::preferred_context_formatting_style_unhooked).
    ///
    /// # Examples
    ///
    /// Changing the message of an error, but still showing its source:
    ///
    /// ```
    /// use std::{fmt, io};
    ///
    /// use rootcause::{
    ///     ReportRef,
    ///     handlers::{ContextFormattingStyle, FormattingFunction},
    ///     hooks::{Hooks, context_formatter::ContextFormatterHook},
    ///     markers::{Local, Uncloneable},
    ///     prelude::*,
    /// };
    ///
    /// #[derive(Debug, thiserror::Error)]
    /// #[error("Invalid data")]
    /// struct InvalidData(#[source] io::Error);
    ///
    /// struct InvalidDataFormatter;
    ///
    /// impl ContextFormatterHook<InvalidData> for InvalidDataFormatter {
    ///     fn display(
    ///         &self,
    ///         _report: ReportRef<'_, InvalidData, Uncloneable, Local>,
    ///         f: &mut fmt::Formatter<'_>,
    ///     ) -> fmt::Result {
    ///         write!(f, "The file is damaged")
    ///     }
    ///
    ///     // Without this, the source would not be shown
    ///     fn preferred_context_formatting_style(
    ///         &self,
    ///         report: ReportRef<'_, InvalidData, Uncloneable, Local>,
    ///         report_formatting_function: FormattingFunction,
    ///     ) -> ContextFormattingStyle {
    ///         report.preferred_context_formatting_style_unhooked(report_formatting_function)
    ///     }
    /// }
    ///
    /// Hooks::new()
    ///     .context_formatter::<InvalidData, _>(InvalidDataFormatter)
    ///     .install()
    ///     .expect("hooks are already installed");
    ///
    /// let error = InvalidData(io::Error::other("unexpected end of file"));
    /// let report: Report<InvalidData> = report!(error);
    /// assert!(report.to_string().contains("● The file is damaged"));
    /// assert!(report.to_string().contains("unexpected end of file"));
    /// ```
    fn preferred_context_formatting_style(
        &self,
        report: ReportRef<'_, C, Uncloneable, Local>,
        report_formatting_function: FormattingFunction,
    ) -> ContextFormattingStyle {
        // A hook can be used to hide the details of an error, so the sources are
        // not shown unless the hook asks for them
        report
            .preferred_context_formatting_style_unhooked(report_formatting_function)
            .with_follow_source(false)
    }
}

impl<C, H> StoredHook for Hook<C, H>
where
    C: 'static,
    H: ContextFormatterHook<C>,
{
    unsafe fn display(
        &self,
        report: ReportRef<'_, Dynamic, Uncloneable, Local>,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        // SAFETY:
        // 1. Guaranteed by the caller
        let report = unsafe { report.downcast_report_unchecked::<C>() };
        self.hook.display(report, formatter)
    }

    unsafe fn debug(
        &self,
        report: ReportRef<'_, Dynamic, Uncloneable, Local>,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        // SAFETY:
        // 1. Guaranteed by the caller
        let report = unsafe { report.downcast_report_unchecked::<C>() };
        self.hook.debug(report, formatter)
    }

    unsafe fn preferred_context_formatting_style(
        &self,
        report: ReportRef<'_, Dynamic, Uncloneable, Local>,
        report_formatting_function: FormattingFunction,
    ) -> ContextFormattingStyle {
        // SAFETY:
        // 1. Guaranteed by the caller
        let report = unsafe { report.downcast_report_unchecked::<C>() };
        self.hook
            .preferred_context_formatting_style(report, report_formatting_function)
    }
}

pub(crate) fn display_context(
    report: ReportRef<'_, Dynamic, Uncloneable, Local>,
    formatter: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    use_hooks(|hook_data: Option<&HookData>| {
        if let Some(hook_data) = hook_data {
            let context_formatters: &HookMap = &hook_data.context_formatters;

            if let Some(hook) = context_formatters.get(report.current_context_type_id()) {
                // SAFETY:
                // 1. The call to `get` guarantees that the returned hook is of type `Hook<C,
                //    H>`, and `TypeId::of<C>() == report.current_context_type_id()`. Therefore
                //    the type `C` stored in the context matches the `C` from type `Hook<C, H>`.
                unsafe {
                    // @add-unsafe-context: StoredHook
                    return hook.display(report, formatter);
                }
            }
        }
        fmt::Display::fmt(&report.format_current_context_unhooked(), formatter)
    })
}

pub(crate) fn debug_context(
    report: ReportRef<'_, Dynamic, Uncloneable, Local>,
    formatter: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    use_hooks(|hook_data: Option<&HookData>| {
        if let Some(hook_data) = hook_data {
            let context_formatters: &HookMap = &hook_data.context_formatters;

            if let Some(hook) = context_formatters.get(report.current_context_type_id()) {
                // SAFETY:
                // 1. The call to `get` guarantees that the returned hook is of type `Hook<C,
                //    H>`, and `TypeId::of<C>() == report.current_context_type_id()`. Therefore
                //    the type `C` stored in the context matches the `C` from type `Hook<C, H>`.
                unsafe {
                    // @add-unsafe-context: StoredHook
                    return hook.debug(report, formatter);
                }
            }
        }
        fmt::Debug::fmt(&report.format_current_context_unhooked(), formatter)
    })
}

/// # Arguments
///
/// - `report_formatting_function`: Whether the report in which this context
///   will be embedded is being formatted using [`Display`] formatting or
///   [`Debug`]
///
/// [`Display`]: core::fmt::Display
/// [`Debug`]: core::fmt::Debug
pub(crate) fn get_preferred_context_formatting_style(
    report: ReportRef<'_, Dynamic, Uncloneable, Local>,
    report_formatting_function: FormattingFunction,
) -> ContextFormattingStyle {
    use_hooks(|hook_data: Option<&HookData>| {
        if let Some(hook_data) = hook_data {
            let context_formatters: &HookMap = &hook_data.context_formatters;

            if let Some(hook) = context_formatters.get(report.current_context_type_id()) {
                // SAFETY:
                // 1. The call to `get` guarantees that the returned hook is of type `Hook<C,
                //    H>`, and `TypeId::of<C>() == report.current_context_type_id()`. Therefore
                //    the type `C` stored in the context matches the `C` from type `Hook<C, H>`.
                unsafe {
                    return hook
                        .preferred_context_formatting_style(report, report_formatting_function);
                }
            }
        }
        report.preferred_context_formatting_style_unhooked(report_formatting_function)
    })
}
