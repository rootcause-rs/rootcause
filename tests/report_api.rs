//! Tests for the public methods of [`Report`], [`ReportMut`] and [`ReportRef`],
//! and for the `local_*` methods of [`ResultExt`] and [`OptionExt`].
//!
//! Many of these methods have no doc example. CI runs these tests under Miri,
//! to check the `unsafe` code in the methods.
//!
//! Most methods that return a plain reference with the lifetime `'a` are called
//! from a function with that lifetime in its signature. A shorter lifetime
//! would be a compile error.

use std::{
    any::{Any, TypeId},
    error::Error,
    fmt, io,
    rc::Rc,
};

use rootcause::{
    ReportConversion, ReportMut, ReportRef,
    handlers::{ContextFormattingStyle, FormattingFunction},
    hooks::{
        Hooks, builtin_hooks::report_formatter::DefaultReportFormatter,
        context_formatter::ContextFormatterHook, report_formatter::ReportFormatter,
    },
    markers::{Cloneable, Dynamic, Local, Mutable, ObjectMarkerFor, SendSync, Uncloneable},
    option_ext::OptionExt,
    prelude::*,
    report_attachments::ReportAttachments,
    report_collection::ReportCollection,
};

/// An error with a source.
#[derive(Debug)]
struct AppError {
    message: String,
    source: io::Error,
}

impl AppError {
    fn new(message: &str) -> Self {
        AppError {
            message: message.to_owned(),
            source: io::Error::from(io::ErrorKind::NotFound),
        }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for AppError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.source)
    }
}

/// An error that is not `Send + Sync`.
#[derive(Debug)]
struct LocalError(Rc<str>);

impl fmt::Display for LocalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for LocalError {}

/// A context that any report can be converted to.
struct Converted;

impl<C, O, T> ReportConversion<C, O, T> for Converted
where
    Converted: ObjectMarkerFor<T>,
{
    fn convert_report(report: Report<C, O, T>) -> Report<Self, Mutable, T> {
        report.context_custom::<handlers::Any, _>(Converted)
    }
}

/// A value that is not `Send + Sync`.
fn rc() -> Rc<str> {
    "rc".into()
}

/// Returns a report with one attachment besides the location, and one child.
fn sample() -> Report<AppError> {
    let child: Report = report!("child");
    child
        .context_custom::<handlers::Error, _>(AppError::new("parent"))
        .attach("attachment")
}

fn last_attachment_handler<C, T>(report: &Report<C, Mutable, T>) -> TypeId {
    report
        .attachments()
        .iter()
        .next_back()
        .unwrap()
        .inner_handler_type_id()
}

/// A formatter that prints the function it is called with.
#[derive(Debug)]
struct FunctionFormatter;

impl ReportFormatter for FunctionFormatter {
    fn format_reports(
        &self,
        _reports: &[ReportRef<'_, Dynamic, Uncloneable, Local>],
        f: &mut fmt::Formatter<'_>,
        function: FormattingFunction,
    ) -> fmt::Result {
        write!(f, "{function:?}")
    }
}

/// A context with an installed formatting hook, which only affects this type.
#[derive(Debug)]
struct Hooked;

impl fmt::Display for Hooked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("display handler")
    }
}

struct HookedFormatter;

impl ContextFormatterHook<Hooked> for HookedFormatter {
    fn display(
        &self,
        _report: ReportRef<'_, Hooked, Uncloneable, Local>,
        f: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        f.write_str("display hook")
    }

    fn debug(
        &self,
        _report: ReportRef<'_, Hooked, Uncloneable, Local>,
        f: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        f.write_str("debug hook")
    }

    fn preferred_context_formatting_style(
        &self,
        _report: ReportRef<'_, Hooked, Uncloneable, Local>,
        _report_formatting_function: FormattingFunction,
    ) -> ContextFormattingStyle {
        ContextFormattingStyle::new(FormattingFunction::Debug)
    }
}

#[test]
fn report_constructors() {
    fn check<T>(report: &Report<AppError, Mutable, T>, handler: TypeId) {
        assert_eq!(report.current_context().message, "error");
        assert_eq!(report.current_context_handler_type_id(), handler);
        assert_eq!(report.children().len(), 0);
        // The location of the caller
        assert_eq!(report.attachments().len(), 1);
    }
    let error = || AppError::new("error");
    let error_handler = TypeId::of::<handlers::Error>();
    let debug_handler = TypeId::of::<handlers::Debug>();

    check::<SendSync>(&Report::new(error()), error_handler);
    check(&Report::new_sendsync(error()), error_handler);
    check(&Report::new_local(error()), error_handler);
    check::<SendSync>(
        &Report::new_custom::<handlers::Debug>(error()),
        debug_handler,
    );
    check(
        &Report::new_sendsync_custom::<handlers::Debug>(error()),
        debug_handler,
    );
    check(
        &Report::new_local_custom::<handlers::Debug>(error()),
        debug_handler,
    );
}

#[test]
fn report_parts() {
    let (context, children, attachments) = sample().into_parts();
    assert_eq!(context.message, "parent");
    assert_eq!(children.len(), 1);
    assert_eq!(attachments.len(), 2);

    // The hooks add another location
    let report: Report<AppError> =
        Report::from_parts::<handlers::Error>(context, children, attachments);
    assert_eq!(report.children().len(), 1);
    assert_eq!(report.attachments().len(), 3);

    let (context, children, attachments) = report.into_parts();
    let report: Report<AppError> =
        Report::from_parts_unhooked::<handlers::Error>(context, children, attachments);
    assert_eq!(report.children().len(), 1);
    assert_eq!(report.attachments().len(), 3);

    assert_eq!(report.into_current_context().message, "parent");
}

#[test]
fn report_context_methods() {
    let report: Report<String> = sample().context_transform(|error| error.message + "!");
    assert_eq!(report.current_context(), "parent!");
    assert_eq!(report.children().len(), 1);
    assert_eq!(report.attachments().len(), 2);

    let report: Report<&str> = report.context("context");
    assert_eq!(report.children().len(), 1);

    let report: Report<&str> = report.context_custom::<handlers::Debug, _>("custom");
    assert_eq!(
        report.current_context_handler_type_id(),
        TypeId::of::<handlers::Debug>()
    );
    let contexts: Vec<String> = report
        .iter_reports()
        .map(|report| format!("{:?}", report.format_current_context()))
        .collect();
    assert_eq!(
        contexts,
        ["\"custom\"", "\"context\"", "\"parent!\"", "\"child\""]
    );
}

#[test]
fn report_context_to() {
    let report: Report<Converted> = sample().context_to();
    let child = report.children().get(0).unwrap();
    assert!(child.downcast_current_context::<AppError>().is_some());
}

#[test]
fn report_modification() {
    let mut report: Report<AppError> = sample().attach_custom::<handlers::Debug, _>("debug");
    assert_eq!(
        last_attachment_handler(&report),
        TypeId::of::<handlers::Debug>()
    );
    assert_eq!(report.attachments().len(), 3);

    report.attachments_mut().push("pushed".into());
    assert_eq!(report.attachments().len(), 4);

    let child: Report = report!("second child");
    report.children_mut().push(child.into_cloneable());
    assert_eq!(report.children().len(), 2);

    report.current_context_mut().message.push_str(" 1");
    report
        .current_context_as_any_mut()
        .downcast_mut::<AppError>()
        .unwrap()
        .message
        .push_str(" 2");
    report.as_mut().current_context_mut().message.push_str(" 3");
    assert_eq!(report.current_context().message, "parent 1 2 3");
}

#[test]
fn report_ownership() {
    let report: Report<AppError, Cloneable> = sample().into_cloneable();
    let clone = report.clone();
    assert_eq!(report.strong_count(), 2);

    let report: Report<AppError, Cloneable> = report.try_into_mutable().unwrap_err();
    drop(clone);
    let mut report: Report<AppError> = report.try_into_mutable().unwrap();
    assert_eq!(report.strong_count(), 1);

    report.current_context_mut().message.push_str("-edited");
    assert_eq!(report.current_context().message, "parent-edited");
}

#[test]
fn iteration_order() {
    macro_rules! check {
        ($report:expr) => {{
            let report = $report;
            let all = report
                .iter_reports()
                .map(|r| r.format_current_context().to_string());
            assert_eq!(all.collect::<Vec<_>>(), ["root", "a", "a1", "b"]);
            let sub = report
                .iter_sub_reports()
                .map(|r| r.format_current_context().to_string());
            assert_eq!(sub.collect::<Vec<_>>(), ["a", "a1", "b"]);
        }};
    }

    let a: Report<&str> = report!("a1").context("a");
    let b: Report = report!("b");
    let mut report: Report = report!("root");
    report
        .children_mut()
        .push(a.into_dynamic().into_cloneable());
    report.children_mut().push(b.into_cloneable());

    check!(&report);
    check!(report.as_ref());
    check!(report.as_mut());
}

#[test]
fn report_iter_downcast_context() {
    let report: Report = sample().into_dynamic();
    let mut contexts = report.iter_downcast_context::<AppError>();
    assert_eq!(contexts.next().unwrap().message, "parent");
    assert!(contexts.next().is_none());
}

#[test]
fn report_downcasts() {
    let report: Report = sample().into_dynamic();
    assert_eq!(report.current_context_type_id(), TypeId::of::<AppError>());
    assert!(report.current_context_type_name().ends_with("AppError"));
    assert!(report.current_context_as_any().is::<AppError>());

    assert!(report.downcast_current_context::<String>().is_none());
    let context: &AppError = report.downcast_current_context().unwrap();
    assert_eq!(context.message, "parent");
    // SAFETY:
    // 1. The type was checked above
    let context: &AppError = unsafe { report.downcast_current_context_unchecked() };
    assert_eq!(context.message, "parent");

    let report: Report = report.downcast_report::<String>().unwrap_err();
    let report: Report<AppError> = report.downcast_report().unwrap();
    assert_eq!(report.current_context().message, "parent");

    let report: Report = report.into_dynamic();
    // SAFETY:
    // 1. The type was checked above
    let mut report: Report<AppError> = unsafe { report.downcast_report_unchecked() };
    report.current_context_mut().message.push_str("-edited");
    assert_eq!(report.into_current_context().message, "parent-edited");
}

#[test]
fn report_local() {
    let mut report: Report<AppError, Mutable, Local> =
        sample().into_local().attach(Rc::<str>::from("rc"));
    assert_eq!(report.attachments().len(), 3);

    let report_mut: ReportMut<'_, AppError, Local> = report.as_mut().attach(Rc::<str>::from("rc"));
    assert_eq!(report_mut.attachments().len(), 4);

    let report: Report<LocalError, Mutable, Local> = report.context(LocalError("local".into()));
    assert_eq!(report.children().len(), 1);
    assert_eq!(&*report.into_current_context().0, "local");
}

#[test]
fn report_mut_context() {
    fn context<'a>(report: ReportMut<'a, AppError>) -> &'a mut AppError {
        report.into_current_context_mut()
    }
    fn context_as_any<'a>(report: ReportMut<'a>) -> &'a mut (dyn Any + 'static) {
        report.into_current_context_as_any_mut()
    }

    let mut report: Report<AppError> = sample();
    let mut report_mut: ReportMut<'_, AppError> = report.as_mut();
    report_mut.current_context_mut().message.push_str(" 1");
    report_mut
        .current_context_as_any_mut()
        .downcast_mut::<AppError>()
        .unwrap()
        .message
        .push_str(" 2");
    assert_eq!(report_mut.current_context().message, "parent 1 2");
    assert!(report_mut.current_context_as_any().is::<AppError>());

    context(report.as_mut()).message.push_str(" 3");
    context_as_any(report.as_mut().into_dynamic())
        .downcast_mut::<AppError>()
        .unwrap()
        .message
        .push_str(" 4");
    assert_eq!(report.current_context().message, "parent 1 2 3 4");
}

#[test]
fn report_mut_children_and_attachments() {
    fn children<'a>(report: ReportMut<'a, AppError>) -> &'a mut ReportCollection {
        report.into_children_mut()
    }
    fn attachments<'a>(report: ReportMut<'a, AppError>) -> &'a mut ReportAttachments {
        report.into_attachments_mut()
    }
    let child = || -> Report<Dynamic, Cloneable> { report!("another child").into_cloneable() };

    let mut report: Report<AppError> = sample();
    let mut report_mut: ReportMut<'_, AppError> = report.as_mut();
    report_mut.children_mut().push(child());
    assert_eq!(report_mut.children().len(), 2);
    report_mut.attachments_mut().push("pushed".into());
    assert_eq!(report_mut.attachments().len(), 3);

    let report_mut: ReportMut<'_, AppError> = report_mut
        .attach("attached")
        .attach_custom::<handlers::Debug, _>("custom");
    assert_eq!(report_mut.attachments().len(), 5);
    assert_eq!(
        last_attachment_handler(&report),
        TypeId::of::<handlers::Debug>()
    );

    children(report.as_mut()).push(child());
    assert_eq!(report.children().len(), 3);
    attachments(report.as_mut()).push("pushed".into());
    assert_eq!(report.attachments().len(), 6);
}

#[test]
fn report_mut_reborrows() {
    fn into_ref<'a>(report: ReportMut<'a, AppError>) -> ReportRef<'a, AppError, Uncloneable> {
        report.into_ref()
    }

    let mut report: Report<AppError> = sample();
    let mut report_mut: ReportMut<'_, AppError> = report.as_mut();
    let reborrowed: ReportMut<'_, AppError> = report_mut.as_mut();
    reborrowed
        .into_current_context_mut()
        .message
        .push_str("-edited");

    // The original can still be used after the reborrow
    report_mut.attachments_mut().push("pushed".into());
    let report_ref: ReportRef<'_, AppError, Uncloneable> = report_mut.as_ref();
    assert_eq!(report_ref.current_context().message, "parent-edited");
    assert_eq!(report_mut.strong_count(), 1);

    let report_ref: ReportRef<'_, AppError, Uncloneable> = into_ref(report_mut);
    assert_eq!(report_ref.attachments().len(), 3);
}

#[test]
fn report_mut_downcasts() {
    fn downcast<'a>(report: ReportMut<'a>) -> Option<ReportMut<'a, AppError>> {
        report.downcast_report().ok()
    }

    let mut report: Report = sample().into_dynamic();
    let mut report_mut: ReportMut<'_> = report.as_mut();
    assert_eq!(
        report_mut.current_context_type_id(),
        TypeId::of::<AppError>()
    );
    assert!(report_mut.current_context_type_name().ends_with("AppError"));

    assert!(report_mut.downcast_current_context::<String>().is_none());
    assert!(
        report_mut
            .downcast_current_context_mut::<String>()
            .is_none()
    );
    let context: &mut AppError = report_mut.downcast_current_context_mut().unwrap();
    context.message.push_str(" 1");
    // SAFETY:
    // 1. The type was checked above
    let context: &mut AppError = unsafe { report_mut.downcast_current_context_mut_unchecked() };
    context.message.push_str(" 2");

    let context: &AppError = report_mut.downcast_current_context().unwrap();
    assert_eq!(context.message, "parent 1 2");
    // SAFETY:
    // 1. The type was checked above
    let context: &AppError = unsafe { report_mut.downcast_current_context_unchecked() };
    assert_eq!(context.message, "parent 1 2");

    let report_mut: ReportMut<'_> = report_mut.downcast_report::<String>().unwrap_err();
    let mut report_mut: ReportMut<'_, AppError> = downcast(report_mut).unwrap();
    report_mut.current_context_mut().message.push_str(" 3");

    // SAFETY:
    // 1. The type was checked above
    let mut report_mut: ReportMut<'_, AppError> =
        unsafe { report_mut.into_dynamic().downcast_report_unchecked() };
    report_mut.current_context_mut().message.push_str(" 4");
    assert_eq!(report_mut.current_context().message, "parent 1 2 3 4");
}

#[test]
fn report_ref_accessors() {
    fn parts<'a>(
        report: ReportRef<'a, AppError, Uncloneable>,
    ) -> (&'a AppError, &'a ReportCollection, &'a ReportAttachments) {
        (
            report.current_context(),
            report.children(),
            report.attachments(),
        )
    }

    let report: Report<AppError> = sample();
    let (context, children, attachments) = parts(report.as_ref());
    assert_eq!(context.message, "parent");
    assert_eq!(children.len(), 1);
    assert_eq!(attachments.len(), 2);

    let report_ref: ReportRef<'_, AppError, Uncloneable> = report.as_ref();
    assert_eq!(report_ref.strong_count(), 1);
    assert_eq!(report_ref.into_local().children().len(), 1);
}

#[test]
fn report_ref_clone_arc() {
    let report: Report<AppError, Cloneable> = sample().into_cloneable();
    let report_ref: ReportRef<'_, AppError, Cloneable> = report.as_ref();

    let clone: Report<AppError, Cloneable> = report_ref.clone_arc();
    let from: Report<AppError, Cloneable> = report_ref.into();
    assert_eq!(report_ref.strong_count(), 3);
    assert_eq!(report_ref.into_uncloneable().strong_count(), 3);

    drop((report, from));
    assert_eq!(clone.strong_count(), 1);
    assert_eq!(clone.current_context().message, "parent");
}

#[test]
fn report_ref_downcasts() {
    type DynRef<'a> = ReportRef<'a, Dynamic, Uncloneable>;
    type TypedRef<'a> = ReportRef<'a, AppError, Uncloneable>;

    fn context<'a>(report: DynRef<'a>) -> Option<&'a AppError> {
        report.downcast_current_context()
    }
    fn context_as_any<'a>(report: DynRef<'a>) -> &'a (dyn Any + 'static) {
        report.current_context_as_any()
    }
    fn source<'a>(report: DynRef<'a>) -> Option<&'a (dyn Error + 'static)> {
        report.current_context_error_source()
    }
    /// # Safety
    ///
    /// 1. The context must be an `AppError`
    unsafe fn context_unchecked<'a>(report: DynRef<'a>) -> &'a AppError {
        // SAFETY:
        // 1. Guaranteed by the caller
        unsafe { report.downcast_current_context_unchecked() }
    }
    /// # Safety
    ///
    /// 1. The context must be an `AppError`
    unsafe fn report_unchecked<'a>(report: DynRef<'a>) -> TypedRef<'a> {
        // SAFETY:
        // 1. Guaranteed by the caller
        unsafe { report.downcast_report_unchecked() }
    }

    let report: Report<AppError> = sample();
    let report_ref: ReportRef<'_, Dynamic, Uncloneable> = report.as_ref().into_dynamic();
    assert_eq!(
        report_ref.current_context_type_id(),
        TypeId::of::<AppError>()
    );
    assert!(report_ref.current_context_type_name().ends_with("AppError"));
    assert!(context_as_any(report_ref).is::<AppError>());
    assert!(source(report_ref).unwrap().is::<io::Error>());

    assert!(report_ref.downcast_current_context::<String>().is_none());
    assert_eq!(context(report_ref).unwrap().message, "parent");
    // SAFETY:
    // 1. The type was checked above
    let context: &AppError = unsafe { context_unchecked(report_ref) };
    assert_eq!(context.message, "parent");

    assert!(report_ref.downcast_report::<String>().is_none());
    let typed: ReportRef<'_, AppError, Uncloneable> = report_ref.downcast_report().unwrap();
    assert_eq!(typed.current_context().message, "parent");
    // SAFETY:
    // 1. The type was checked above
    let typed: ReportRef<'_, AppError, Uncloneable> = unsafe { report_unchecked(report_ref) };
    assert_eq!(typed.current_context().message, "parent");
}

/// The formatting and handler methods, which exist on all three types.
#[test]
fn formatting() {
    macro_rules! check {
        ($report:expr) => {{
            let report = $report;
            assert_eq!(report.format_current_context().to_string(), "parent");
            let output = report
                .format_with(&DefaultReportFormatter::ASCII)
                .to_string();
            assert!(output.is_ascii());
            assert!(output.contains("parent") && output.contains("child"));
            let output = report.format_with(&FunctionFormatter);
            assert_eq!(format!("{output} {output:?}"), "Display Debug");

            assert_eq!(
                report.current_context_handler_type_id(),
                TypeId::of::<handlers::Error>()
            );
            let source = report.current_context_error_source().unwrap();
            assert!(source.is::<io::Error>());
            for style in [
                report.preferred_context_formatting_style(FormattingFunction::Debug),
                report.preferred_context_formatting_style_unhooked(FormattingFunction::Debug),
            ] {
                assert_eq!(style.function, FormattingFunction::Debug);
                assert!(style.follow_source);
            }
        }};
    }

    let mut report: Report<AppError> = sample();
    check!(&report);
    check!(report.as_ref());
    check!(report.as_mut());
}

#[test]
fn unhooked_formatting_ignores_hooks() {
    macro_rules! check {
        ($report:expr) => {{
            let report = $report;
            let context = report.format_current_context();
            assert_eq!(format!("{context} {context:?}"), "display hook debug hook");
            let context = report.format_current_context_unhooked();
            assert_eq!(format!("{context} {context:?}"), "display handler Hooked");

            let display = FormattingFunction::Display;
            let style = report.preferred_context_formatting_style(display);
            assert_eq!(style.function, FormattingFunction::Debug);
            let style = report.preferred_context_formatting_style_unhooked(display);
            assert_eq!(style.function, FormattingFunction::Display);
        }};
    }

    Hooks::new()
        .context_formatter::<Hooked, _>(HookedFormatter)
        .install()
        .unwrap();

    let mut report: Report<Hooked> = report!(Hooked);
    check!(&report);
    check!(report.as_ref());
    check!(report.as_mut());
}

#[test]
fn as_dyn_error() {
    fn check_send_sync(error: &(dyn Error + Send + Sync), expected: &str) {
        check(error, expected);
    }
    fn check(error: &dyn Error, expected: &str) {
        assert_eq!(error.to_string(), expected);
        assert!(error.source().is_none());
    }

    let mut report: Report<AppError> = sample();
    let expected = report.to_string();
    check_send_sync(report.as_dyn_error(), &expected);
    check_send_sync(report.as_ref().as_dyn_error(), &expected);
    check_send_sync(report.as_mut().as_dyn_error(), &expected);

    let mut report: Report<AppError, Mutable, Local> = report.into_local();
    check(report.as_dyn_error(), &expected);
    check(report.as_ref().as_dyn_error(), &expected);
    check(report.as_mut().as_dyn_error(), &expected);
}

/// The `local_*` methods accept errors, contexts and attachments that are not
/// `Send + Sync`.
#[test]
fn result_ext_local() {
    type Result<C> = std::result::Result<(), Report<C, Mutable, Local>>;

    fn error() -> std::result::Result<(), LocalError> {
        Err(LocalError("error".into()))
    }
    /// The report has the given context, and the error as its child.
    fn check_context<H: 'static>(result: Result<Rc<str>>) {
        let report = result.unwrap_err();
        assert_eq!(report.current_context_handler_type_id(), TypeId::of::<H>());
        assert_eq!(&**report.current_context(), "rc");
        let child = report.children().get(0).unwrap();
        assert!(child.downcast_current_context::<LocalError>().is_some());
    }
    /// The report has the error as its context, and an attachment.
    fn check_attachment<H: 'static>(result: Result<LocalError>) {
        let report = result.unwrap_err();
        assert_eq!(last_attachment_handler(&report), TypeId::of::<H>());
        assert_eq!(&*report.current_context().0, "error");
        let attachments = report.attachments();
        assert!(
            attachments
                .iter()
                .any(|a| a.downcast_inner::<Rc<str>>().is_some())
        );
    }

    let result: Result<LocalError> = error().local_into_report();
    assert_eq!(&*result.unwrap_err().current_context().0, "error");

    check_context::<handlers::Display>(error().local_context(rc()));
    check_context::<handlers::Display>(error().local_context_with(rc));
    check_context::<handlers::Debug>(error().local_context_custom::<handlers::Debug, _>(rc()));
    check_context::<handlers::Debug>(
        error().local_context_custom_with::<handlers::Debug, _, _>(rc),
    );

    let result: Result<Converted> = error().local_context_to();
    assert_eq!(result.unwrap_err().children().len(), 1);
    let result: Result<Rc<str>> = error().local_context_transform(|error| error.0);
    let report = result.unwrap_err();
    assert_eq!(&**report.current_context(), "error");
    assert_eq!(report.children().len(), 0);

    check_attachment::<handlers::Display>(error().local_attach(rc()));
    check_attachment::<handlers::Display>(error().local_attach_with(rc));
    check_attachment::<handlers::Debug>(error().local_attach_custom::<handlers::Debug, _>(rc()));
    check_attachment::<handlers::Debug>(
        error().local_attach_custom_with::<handlers::Debug, _, _>(rc),
    );
}

#[test]
fn option_ext_local() {
    fn check<H: 'static>(result: Result<(), Report<Rc<str>, Mutable, Local>>) {
        let report = result.unwrap_err();
        assert_eq!(report.current_context_handler_type_id(), TypeId::of::<H>());
        assert_eq!(&**report.current_context(), "rc");
        assert_eq!(report.children().len(), 1);
    }

    check::<handlers::Display>(None.local_context(rc()));
    check::<handlers::Display>(None.local_context_with(rc));
    check::<handlers::Debug>(None.local_context_custom::<handlers::Debug, _>(rc()));
    check::<handlers::Debug>(None.local_context_custom_with::<handlers::Debug, _, _>(rc));

    let result: Result<(), Report<Converted, Mutable, Local>> = None.local_context_to();
    assert_eq!(result.unwrap_err().children().len(), 1);
}
