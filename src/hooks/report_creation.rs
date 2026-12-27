//! Hooks that run when a report is created.
//!
//! There are two kinds:
//!
//! - An [`AttachmentCollector`] adds the same kind of attachment to every report. A
//!   closure is often enough. Add it with [`Hooks::attachment_collector`].
//! - A [`ReportCreationHook`] can inspect and modify the report, for example to
//!   only add an attachment to some types of errors. It can also count or log
//!   new reports. Add it with [`Hooks::report_creation_hook`].
//!
//! [`context`] creates a new report, so a collector adds its attachment to each
//! context. To add an attachment only once, use a [`ReportCreationHook`] that
//! checks that the report has no [`children`].
//!
//! A hook sees the context, the children, the attachments that were passed to
//! [`Report::from_parts`], and the attachments from the hooks that were added
//! earlier. Attachments that are added with [`attach`] come later, so the hooks do
//! not see them.
//!
//! The hooks run every time an error is converted to a report, even if the
//! report is never printed, so avoid slow operations in them. A hook that
//! always creates a report causes infinite recursion, because the new report
//! runs the hooks again.
//!
//! [`Hooks::attachment_collector`]: crate::hooks::Hooks::attachment_collector
//! [`Hooks::report_creation_hook`]: crate::hooks::Hooks::report_creation_hook
//! [`context`]: crate::Report::context
//! [`children`]: ReportMut::children
//! [`Report::from_parts`]: crate::Report::from_parts
//! [`attach`]: crate::Report::attach

use alloc::boxed::Box;
use core::fmt;

use rootcause_internals::handlers::AttachmentHandler;

use crate::{
    ReportMut, handlers,
    hooks::{
        HookCallback, HookData,
        builtin_hooks::location::{Location, LocationHandler},
        use_hooks,
    },
    markers::{Dynamic, Local, SendSync},
    report_attachment::ReportAttachment,
};

/// Internal trait for stored report creation hooks.
pub(crate) trait StoredReportCreationHook: 'static + Send + Sync + core::fmt::Debug {
    #[track_caller]
    fn on_local_creation(&self, report: ReportMut<'_, Dynamic, Local>);

    #[track_caller]
    fn on_sendsync_creation(&self, report: ReportMut<'_, Dynamic, SendSync>);
}

/// A hook that can inspect and modify every new report.
///
/// There is one method for each thread safety marker. They often do the same
/// thing, so the example uses a generic function for both. Both are
/// `#[track_caller]`, so [`Location::caller`](core::panic::Location::caller)
/// returns the location where the report was created.
///
/// # Examples
///
/// ```
/// use std::io;
///
/// use rootcause::{
///     ReportMut,
///     hooks::{Hooks, report_creation::ReportCreationHook},
///     markers::{Dynamic, Local, ObjectMarkerFor, SendSync},
///     prelude::*,
/// };
///
/// struct RetryHint;
///
/// fn add_hint<T>(mut report: ReportMut<'_, Dynamic, T>)
/// where
///     &'static str: ObjectMarkerFor<T>,
/// {
///     let error: Option<&io::Error> = report.downcast_current_context();
///     if error.is_some_and(|error| error.kind() == io::ErrorKind::TimedOut) {
///         report.attach("hint: try again later");
///     }
/// }
///
/// impl ReportCreationHook for RetryHint {
///     fn on_local_creation(&self, report: ReportMut<'_, Dynamic, Local>) {
///         add_hint(report);
///     }
///
///     fn on_sendsync_creation(&self, report: ReportMut<'_, Dynamic, SendSync>) {
///         add_hint(report);
///     }
/// }
///
/// Hooks::new()
///     .report_creation_hook(RetryHint)
///     .install()
///     .expect("hooks are already installed");
///
/// let timeout: Report<io::Error> = report!(io::Error::from(io::ErrorKind::TimedOut));
/// assert!(timeout.to_string().contains("hint: try again later"));
///
/// let not_found: Report<io::Error> = report!(io::Error::from(io::ErrorKind::NotFound));
/// assert!(!not_found.to_string().contains("hint"));
/// ```
pub trait ReportCreationHook: 'static + Send + Sync {
    /// Called when a [`Local`] report is created.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn on_local_creation(&self, report: ReportMut<'_, Dynamic, Local>);

    /// Called when a [`SendSync`] report is created.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn on_sendsync_creation(&self, report: ReportMut<'_, Dynamic, SendSync>);
}

pub(crate) fn creation_hook_to_stored_hook<H>(hook: H) -> Box<dyn StoredReportCreationHook>
where
    H: ReportCreationHook + Send + Sync + 'static,
{
    struct Hook<H> {
        hook: H,
    }

    impl<H> core::fmt::Debug for Hook<H> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "CreationHook<{}>", core::any::type_name::<H>(),)
        }
    }

    impl<H> StoredReportCreationHook for Hook<H>
    where
        H: ReportCreationHook,
    {
        fn on_local_creation(&self, report: ReportMut<'_, Dynamic, Local>) {
            self.hook.on_local_creation(report);
        }

        fn on_sendsync_creation(&self, report: ReportMut<'_, Dynamic, SendSync>) {
            self.hook.on_sendsync_creation(report);
        }
    }

    let hook: Hook<H> = Hook { hook };
    Box::new(hook)
}

pub(crate) fn attachment_hook_to_stored_hook<A, H, C>(
    collector: C,
) -> Box<dyn StoredReportCreationHook>
where
    A: 'static + Send + Sync,
    H: AttachmentHandler<A>,
    C: AttachmentCollector<A> + Send + Sync + 'static,
{
    struct Hook<A, Handler, Collector> {
        collector: Collector,
        _handled_type: core::marker::PhantomData<fn(A) -> A>,
        _handler: core::marker::PhantomData<fn(Handler) -> Handler>,
    }

    impl<A, Handler, Collector> core::fmt::Debug for Hook<A, Handler, Collector> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(
                f,
                "AttachmentCollector<{}, {}, {}>",
                core::any::type_name::<A>(),
                core::any::type_name::<Handler>(),
                core::any::type_name::<Collector>(),
            )
        }
    }

    impl<A, Handler, Collector> StoredReportCreationHook for Hook<A, Handler, Collector>
    where
        A: 'static + Send + Sync,
        Handler: AttachmentHandler<A>,
        Collector: AttachmentCollector<A> + Send + Sync,
    {
        #[track_caller]
        fn on_local_creation(&self, mut report: ReportMut<'_, Dynamic, Local>) {
            let attachment = self.collector.collect();
            report
                .attachments_mut()
                .push(ReportAttachment::new_local_custom::<Handler>(attachment).into_dynamic());
        }

        #[track_caller]
        fn on_sendsync_creation(&self, mut report: ReportMut<'_, Dynamic, SendSync>) {
            let attachment = self.collector.collect();
            report
                .attachments_mut()
                .push(ReportAttachment::new_sendsync_custom::<Handler>(attachment).into_dynamic());
        }
    }

    let hook = Hook {
        collector,
        _handled_type: core::marker::PhantomData,
        _handler: core::marker::PhantomData,
    };
    let hook: Box<Hook<A, H, C>> = Box::new(hook);

    hook
}

/// A hook that adds an attachment to every new report.
///
/// This is implemented for closures that return a value which implements
/// [`Display`](core::fmt::Display) and [`Debug`](core::fmt::Debug). See
/// [`Hooks::attachment_collector`] for an example. Implement the trait yourself to
/// use a handler other than [`handlers::Display`].
///
/// [`Hooks::attachment_collector`]: crate::hooks::Hooks::attachment_collector
///
/// # Examples
///
/// A type that only implements [`Debug`](core::fmt::Debug):
///
/// ```
/// use rootcause::{
///     hooks::{Hooks, report_creation::AttachmentCollector},
///     prelude::*,
/// };
///
/// #[derive(Debug)]
/// struct Load {
///     active_requests: u32,
/// }
///
/// struct LoadCollector;
///
/// impl AttachmentCollector<Load> for LoadCollector {
///     type Handler = handlers::Debug;
///
///     fn collect(&self) -> Load {
///         Load { active_requests: 17 }
///     }
/// }
///
/// Hooks::new()
///     .attachment_collector(LoadCollector)
///     .install()
///     .expect("hooks are already installed");
///
/// let report: Report = report!("Request queue is full");
/// assert!(format!("{report:?}").contains("Load { active_requests: 17 }"));
/// ```
pub trait AttachmentCollector<A>: 'static + Send + Sync {
    /// The handler that formats the attachment.
    type Handler: AttachmentHandler<A>;

    /// Returns the value to attach. Called once for each new report.
    ///
    /// This is `#[track_caller]`, so
    /// [`Location::caller`](core::panic::Location::caller) returns the location
    /// where the report was created. This does not work in a closure, so
    /// implement the trait if you need the location.
    #[cfg_attr(nightly_extra_checks, allow(rustdoc::missing_doc_code_examples))]
    #[track_caller]
    fn collect(&self) -> A;
}

impl<A, F> AttachmentCollector<A> for F
where
    A: 'static + core::fmt::Display + core::fmt::Debug,
    F: 'static + Send + Sync + Fn() -> A,
{
    type Handler = handlers::Display;

    #[track_caller]
    fn collect(&self) -> A {
        (self)()
    }
}

#[track_caller]
pub(crate) fn run_creation_hooks_local(report: ReportMut<'_, Dynamic, Local>) {
    struct Inner<'a>(ReportMut<'a, Dynamic, Local>);
    impl HookCallback<()> for Inner<'_> {
        fn call(self, hook_data: Option<&HookData>) {
            let mut report = self.0;
            if let Some(hook_data) = hook_data {
                for hook in &hook_data.report_creation {
                    hook.on_local_creation(report.as_mut());
                }
            } else {
                report.attachments_mut().push(
                    ReportAttachment::new_local_custom::<LocationHandler>(Location::caller())
                        .into_dynamic(),
                );
            }
        }
    }

    use_hooks(Inner(report))
}

#[track_caller]
pub(crate) fn run_creation_hooks_sendsync(report: ReportMut<'_, Dynamic, SendSync>) {
    struct Inner<'a>(ReportMut<'a, Dynamic, SendSync>);
    impl HookCallback<()> for Inner<'_> {
        fn call(self, hook_data: Option<&HookData>) {
            let mut report = self.0;
            if let Some(hook_data) = hook_data {
                for hook in &hook_data.report_creation {
                    hook.on_sendsync_creation(report.as_mut());
                }
            } else {
                report.attachments_mut().push(
                    ReportAttachment::new_sendsync_custom::<LocationHandler>(Location::caller())
                        .into_dynamic(),
                );
            }
        }
    }

    use_hooks(Inner(report))
}
