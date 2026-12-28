//! Tests for the public methods of [`ReportAttachment`],
//! [`ReportAttachmentRef`], [`ReportAttachmentMut`], [`ReportAttachments`] and
//! [`ReportCollection`], and for their iterators.
//!
//! Many of these methods have no doc example. CI runs these tests under Miri,
//! to check the `unsafe` code in the methods.
//!
//! Most methods that return a plain reference with the lifetime `'a` are called
//! from a function with that lifetime in its signature. A shorter lifetime
//! would be a compile error.

use std::{
    any::{Any, TypeId, type_name},
    fmt,
    rc::Rc,
};

use rootcause::{
    ReportRef,
    handlers::{AttachmentFormattingStyle, AttachmentHandler, FormattingFunction},
    hooks::{
        Hooks,
        attachment_formatter::{AttachmentFormatterHook, AttachmentParent},
        builtin_hooks::{
            location::{Location, LocationHandler},
            report_formatter::DefaultReportFormatter,
        },
    },
    markers::{Cloneable, Dynamic, Local, SendSync},
    prelude::*,
    report_attachment::{ReportAttachment, ReportAttachmentMut, ReportAttachmentRef},
    report_attachments::{
        ReportAttachments, ReportAttachmentsIntoIter, ReportAttachmentsIter,
        ReportAttachmentsIterMut,
    },
    report_collection::{ReportCollection, ReportCollectionIntoIter, ReportCollectionIter},
};

/// A handler that can be recognized by its output and its priority.
struct Marked;

impl<A: fmt::Display> AttachmentHandler<A> for Marked {
    fn display(value: &A, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "display {value}")
    }

    fn debug(value: &A, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "debug {value}")
    }

    fn preferred_formatting_style(
        _value: &A,
        report_formatting_function: FormattingFunction,
    ) -> AttachmentFormattingStyle {
        AttachmentFormattingStyle::new(report_formatting_function).with_priority(7)
    }
}

/// A type with an installed formatting hook, which only affects this type.
struct Hooked;

impl fmt::Display for Hooked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("hooked")
    }
}

struct HookedFormatter;

impl AttachmentFormatterHook<Hooked> for HookedFormatter {
    fn display(
        &self,
        _attachment: ReportAttachmentRef<'_, Hooked>,
        parent: Option<AttachmentParent<'_>>,
        f: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        write!(f, "hook, index {:?}", parent.map(|p| p.attachment_index))
    }

    fn debug(
        &self,
        _attachment: ReportAttachmentRef<'_, Hooked>,
        parent: Option<AttachmentParent<'_>>,
        f: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        write!(
            f,
            "debug hook, index {:?}",
            parent.map(|p| p.attachment_index)
        )
    }

    fn preferred_formatting_style(
        &self,
        _attachment: ReportAttachmentRef<'_, Hooked>,
        report_formatting_function: FormattingFunction,
    ) -> AttachmentFormattingStyle {
        AttachmentFormattingStyle::new(report_formatting_function).with_priority(99)
    }
}

fn text(value: &str) -> ReportAttachment<String> {
    ReportAttachment::new(value.to_owned())
}

fn attachments() -> ReportAttachments {
    ReportAttachments::from([text("a"), text("b"), text("c")])
}

fn error(message: &'static str) -> Report<&'static str, Cloneable> {
    Report::new_sendsync_custom::<handlers::Display>(message).into_cloneable()
}

fn collection() -> ReportCollection<&'static str> {
    ReportCollection::from([error("a"), error("b"), error("c")])
}

#[test]
fn attachment_constructors() {
    let display = TypeId::of::<handlers::Display>();
    let marked = TypeId::of::<Marked>();

    let attachment: ReportAttachment<i32> = ReportAttachment::new(1);
    assert_eq!(attachment.inner_handler_type_id(), display);
    let attachment: ReportAttachment<i32> = ReportAttachment::new_custom::<Marked>(1);
    assert_eq!(attachment.inner_handler_type_id(), marked);
    let attachment: ReportAttachment<i32, SendSync> = ReportAttachment::new_sendsync(1);
    assert_eq!(attachment.inner_handler_type_id(), display);
    let attachment: ReportAttachment<i32, SendSync> =
        ReportAttachment::new_sendsync_custom::<Marked>(1);
    assert_eq!(attachment.inner_handler_type_id(), marked);

    let rc: Rc<str> = "rc".into();
    let attachment: ReportAttachment<Rc<str>, Local> = ReportAttachment::new_local(rc.clone());
    assert_eq!(attachment.inner_handler_type_id(), display);
    let attachment: ReportAttachment<Rc<str>, Local> =
        ReportAttachment::new_local_custom::<Marked>(rc);
    assert_eq!(attachment.inner_handler_type_id(), marked);

    let attachment: ReportAttachment<i32> = 1.into();
    assert_eq!(attachment.inner(), &1);
    let attachment: ReportAttachment = 1.into();
    assert_eq!(attachment.downcast_inner(), Some(&1));
}

#[test]
fn attachment_conversions() {
    let attachment: ReportAttachment<String, Local> = text("a").into_local();
    assert_eq!(attachment.inner(), "a");
    let attachment: ReportAttachment<Dynamic, Local> = attachment.into_dynamic();
    assert_eq!(attachment.downcast_inner::<String>().unwrap(), "a");

    let _: ReportAttachment<String, Local> = text("a").into();
    let _: ReportAttachment<Dynamic, SendSync> = text("a").into_dynamic();
    let attachment: ReportAttachment<Dynamic, Local> = text("a").into_dynamic().into();
    assert_eq!(attachment.to_owned_string(), "a");
}

trait ToOwnedString {
    fn to_owned_string(&self) -> String;
}

impl<A: ?Sized, T> ToOwnedString for ReportAttachment<A, T> {
    fn to_owned_string(&self) -> String {
        self.format_inner().to_string()
    }
}

#[test]
fn attachment_access() {
    let mut attachment: ReportAttachment<String> = text("a");
    attachment.inner_mut().push_str(" 1");
    attachment
        .inner_as_any_mut()
        .downcast_mut::<String>()
        .unwrap()
        .push_str(" 2");
    assert_eq!(attachment.inner(), "a 1 2");
    assert_eq!(
        attachment.inner_as_any().downcast_ref::<String>().unwrap(),
        "a 1 2"
    );
    assert_eq!(attachment.inner_type_id(), TypeId::of::<String>());
    assert_eq!(attachment.inner_type_name(), type_name::<String>());
}

#[test]
fn attachment_downcasts() {
    let mut attachment: ReportAttachment = text("a").into_dynamic();
    assert!(attachment.downcast_inner::<i32>().is_none());
    assert!(attachment.downcast_inner_mut::<i32>().is_none());
    attachment
        .downcast_inner_mut::<String>()
        .unwrap()
        .push_str(" 1");
    // SAFETY:
    // 1. The type was checked above
    unsafe { attachment.downcast_inner_mut_unchecked::<String>() }.push_str(" 2");
    assert_eq!(attachment.downcast_inner::<String>().unwrap(), "a 1 2");
    // SAFETY:
    // 1. The type was checked above
    let inner: &String = unsafe { attachment.downcast_inner_unchecked() };
    assert_eq!(inner, "a 1 2");

    let attachment: ReportAttachment = attachment.downcast_attachment::<i32>().err().unwrap();
    let attachment: ReportAttachment<String> = attachment.downcast_attachment().ok().unwrap();
    // SAFETY:
    // 1. The type was checked above
    let attachment: ReportAttachment<String> =
        unsafe { attachment.into_dynamic().downcast_attachment_unchecked() };
    assert_eq!(attachment.inner(), "a 1 2");
}

#[test]
fn attachment_ref() {
    fn inner<'a>(attachment: ReportAttachmentRef<'a, String>) -> &'a String {
        attachment.inner()
    }
    fn as_any<'a>(attachment: ReportAttachmentRef<'a>) -> &'a (dyn Any + 'static) {
        attachment.inner_as_any()
    }
    fn downcast<'a>(
        attachment: ReportAttachmentRef<'a>,
    ) -> Option<(ReportAttachmentRef<'a, String>, &'a String)> {
        Some((
            attachment.downcast_attachment()?,
            attachment.downcast_inner()?,
        ))
    }
    /// # Safety
    ///
    /// The caller must ensure:
    ///
    /// 1. The attachment is of type `String`.
    unsafe fn downcast_unchecked<'a>(
        attachment: ReportAttachmentRef<'a>,
    ) -> (ReportAttachmentRef<'a, String>, &'a String) {
        // SAFETY:
        // 1. Guaranteed by the caller
        let typed = unsafe { attachment.downcast_attachment_unchecked() };
        // SAFETY:
        // 1. Guaranteed by the caller
        let inner = unsafe { attachment.downcast_inner_unchecked() };
        (typed, inner)
    }

    let attachment: ReportAttachment<String> = text("a");
    let typed: ReportAttachmentRef<'_, String> = attachment.as_ref();
    assert_eq!(inner(typed), "a");
    assert_eq!(typed.inner_type_id(), TypeId::of::<String>());
    assert_eq!(typed.inner_type_name(), type_name::<String>());
    assert_eq!(
        typed.inner_handler_type_id(),
        TypeId::of::<handlers::Display>()
    );

    let dynamic: ReportAttachmentRef<'_> = typed.into_dynamic();
    assert!(as_any(dynamic).is::<String>());
    let (typed, value) = downcast(dynamic).unwrap();
    assert_eq!((typed.inner(), value), (&"a".to_owned(), &"a".to_owned()));
    // SAFETY:
    // 1. The type was checked above
    let (typed, value) = unsafe { downcast_unchecked(dynamic) };
    assert_eq!((typed.inner(), value), (&"a".to_owned(), &"a".to_owned()));
    assert!(dynamic.downcast_attachment::<i32>().is_none());
    assert!(dynamic.downcast_inner::<i32>().is_none());

    let dynamic: ReportAttachmentRef<'_> = typed.into();
    assert_eq!(dynamic.to_string(), "a");
}

#[test]
fn attachment_mut() {
    fn into_inner<'a>(attachment: ReportAttachmentMut<'a, String>) -> &'a mut String {
        attachment.into_inner_mut()
    }
    fn into_any<'a>(attachment: ReportAttachmentMut<'a>) -> &'a mut (dyn Any + 'static) {
        attachment.into_inner_as_any_mut()
    }
    fn into_ref<'a>(
        attachment: ReportAttachmentMut<'a, String>,
    ) -> ReportAttachmentRef<'a, String> {
        attachment.into_ref()
    }

    let mut attachment: ReportAttachment<String> = text("a");
    let mut typed: ReportAttachmentMut<'_, String> = attachment.as_mut();
    typed.inner_mut().push_str(" 1");
    typed
        .inner_as_any_mut()
        .downcast_mut::<String>()
        .unwrap()
        .push_str(" 2");
    // The original can still be used after the reborrow
    typed.as_mut().into_inner_mut().push_str(" 3");
    assert_eq!(typed.inner(), "a 1 2 3");
    assert_eq!(typed.as_ref().inner(), "a 1 2 3");
    assert!(typed.inner_as_any().is::<String>());
    assert_eq!(typed.inner_type_id(), TypeId::of::<String>());
    assert_eq!(typed.inner_type_name(), type_name::<String>());
    assert_eq!(
        typed.inner_handler_type_id(),
        TypeId::of::<handlers::Display>()
    );
    assert_eq!(into_ref(typed).inner(), "a 1 2 3");

    into_inner(attachment.as_mut()).push_str(" 4");
    into_any(attachment.as_mut().into())
        .downcast_mut::<String>()
        .unwrap()
        .push_str(" 5");
    assert_eq!(attachment.inner(), "a 1 2 3 4 5");
}

#[test]
fn attachment_mut_downcasts() {
    fn downcast<'a>(
        attachment: ReportAttachmentMut<'a>,
    ) -> Result<ReportAttachmentMut<'a, String>, ReportAttachmentMut<'a>> {
        attachment.downcast_attachment()
    }

    let mut attachment: ReportAttachment = text("a").into_dynamic();
    let mut dynamic: ReportAttachmentMut<'_> = attachment.as_mut();
    assert!(dynamic.downcast_inner::<i32>().is_none());
    assert!(dynamic.downcast_inner_mut::<i32>().is_none());
    dynamic
        .downcast_inner_mut::<String>()
        .unwrap()
        .push_str(" 1");
    // SAFETY:
    // 1. The type was checked above
    unsafe { dynamic.downcast_inner_mut_unchecked::<String>() }.push_str(" 2");
    assert_eq!(dynamic.downcast_inner::<String>().unwrap(), "a 1 2");
    // SAFETY:
    // 1. The type was checked above
    let inner: &String = unsafe { dynamic.downcast_inner_unchecked() };
    assert_eq!(inner, "a 1 2");

    let dynamic: ReportAttachmentMut<'_> = dynamic.downcast_attachment::<i32>().err().unwrap();
    let mut typed: ReportAttachmentMut<'_, String> = downcast(dynamic).ok().unwrap();
    typed.inner_mut().push_str(" 3");
    // SAFETY:
    // 1. The type was checked above
    let mut typed: ReportAttachmentMut<'_, String> =
        unsafe { typed.into_dynamic().downcast_attachment_unchecked() };
    typed.inner_mut().push_str(" 4");
    assert_eq!(typed.to_string(), "a 1 2 3 4");
}

#[test]
fn attachment_formatting() {
    /// Checks a method on all three attachment types.
    macro_rules! check {
        ($attachment:ident, $method:ident($($arg:expr)?) $(.$field:ident)?, $format:literal, $expected:expr) => {
            assert_eq!(format!($format, $attachment.$method($($arg)?)$(.$field)?), $expected);
            assert_eq!(format!($format, $attachment.as_ref().$method($($arg)?)$(.$field)?), $expected);
            assert_eq!(format!($format, $attachment.as_mut().$method($($arg)?)$(.$field)?), $expected);
        };
    }
    // Other tests in this file do not use the `Hooked` type
    Hooks::new()
        .attachment_formatter::<Hooked, _>(HookedFormatter)
        .install()
        .ok()
        .unwrap();
    let function = FormattingFunction::Display;

    let mut attachment: ReportAttachment<i32> = ReportAttachment::new_custom::<Marked>(1);
    check!(attachment, format_inner(), "{}", "display 1");
    check!(attachment, format_inner(), "{:?}", "debug 1");
    check!(attachment, format_inner_unhooked(), "{}", "display 1");
    check!(attachment, format_inner_unhooked(), "{:?}", "debug 1");
    check!(
        attachment,
        preferred_formatting_style(function).priority,
        "{}",
        "7"
    );
    check!(
        attachment,
        preferred_formatting_style_unhooked(function).priority,
        "{}",
        "7"
    );
    assert_eq!(
        format!("{} {0:?}", attachment.as_ref()),
        "display 1 debug 1"
    );
    assert_eq!(
        format!("{} {0:?}", attachment.as_mut()),
        "display 1 debug 1"
    );

    let mut attachment: ReportAttachment<Hooked> = ReportAttachment::new_custom::<Marked>(Hooked);
    check!(attachment, format_inner(), "{}", "hook, index None");
    check!(attachment, format_inner(), "{:?}", "debug hook, index None");
    check!(attachment, format_inner_unhooked(), "{:?}", "debug hooked");
    let expected = "hook, index None debug hook, index None";
    assert_eq!(format!("{} {0:?}", attachment.as_ref()), expected);
    assert_eq!(format!("{} {0:?}", attachment.as_mut()), expected);
    check!(attachment, format_inner_unhooked(), "{}", "display hooked");
    check!(
        attachment,
        preferred_formatting_style(function).priority,
        "{}",
        "99"
    );
    check!(
        attachment,
        preferred_formatting_style_unhooked(function).priority,
        "{}",
        "7"
    );

    for function in [FormattingFunction::Display, FormattingFunction::Debug] {
        let expected = format!("{function:?}");
        check!(
            attachment,
            preferred_formatting_style(function).function,
            "{:?}",
            expected
        );
        check!(
            attachment,
            preferred_formatting_style_unhooked(function).function,
            "{:?}",
            expected
        );
    }

    let report: Report = report!("a");
    let parent = AttachmentParent::new(report.as_ref().into_uncloneable().into_local(), 3);
    let formatted = attachment.as_ref().format_inner_with_parent(parent);
    assert_eq!(formatted.to_string(), "hook, index Some(3)");
    assert_eq!(format!("{formatted:?}"), "debug hook, index Some(3)");

    let location: ReportAttachment<Location> =
        ReportAttachment::new_custom::<LocationHandler>(Location::caller());
    assert_eq!(location.preferred_formatting_style(function).priority, 20);
}

#[test]
fn attachments_list() {
    let mut list: ReportAttachments = ReportAttachments::new();
    assert!(list.is_empty());
    assert!(list.pop().is_none());
    list.push(text("a").into_dynamic());
    list.extend([text("b"), text("c")]);
    assert_eq!(list.len(), 3);
    assert!(!list.is_empty());
    assert_eq!(list.get(1).unwrap().to_string(), "b");
    assert!(list.get(3).is_none());
    assert_eq!(list.pop().unwrap().to_owned_string(), "c");

    let local: &ReportAttachments<Local> = list.as_local();
    assert_eq!(local.len(), 2);
    let mut local: ReportAttachments<Local> = list.into_local();
    local.push(ReportAttachment::new_local(Rc::<str>::from("rc")).into_dynamic());
    assert_eq!(local.get(2).unwrap().to_string(), "rc");

    let local: ReportAttachments<Local> = attachments().into();
    assert_eq!(local.len(), 3);
    assert_eq!(ReportAttachments::from(vec![text("a")]).len(), 1);
    assert!(ReportAttachments::new_sendsync().is_empty());
    assert!(ReportAttachments::new_local().is_empty());
    assert!(ReportAttachments::<SendSync>::default().is_empty());
    assert!(ReportAttachments::<Local>::default().is_empty());
}

/// Checks an iterator over the values "a", "b" and "c".
fn check_iterator<I>(mut iterator: I, to_string: impl Fn(I::Item) -> String)
where
    I: DoubleEndedIterator + ExactSizeIterator,
{
    assert_eq!(iterator.len(), 3);
    assert_eq!(iterator.next().map(&to_string).unwrap(), "a");
    assert_eq!(iterator.next_back().map(&to_string).unwrap(), "c");
    assert_eq!(iterator.size_hint(), (1, Some(1)));
    assert_eq!(iterator.next().map(&to_string).unwrap(), "b");
    assert_eq!(iterator.len(), 0);
    assert!(iterator.next().is_none());
    assert!(iterator.next_back().is_none());
}

#[test]
fn attachments_iterators() {
    fn items<'a>(iterator: ReportAttachmentsIter<'a>) -> Vec<ReportAttachmentRef<'a>> {
        iterator.collect()
    }
    fn items_mut<'a>(iterator: ReportAttachmentsIterMut<'a>) -> Vec<ReportAttachmentMut<'a>> {
        iterator.collect()
    }

    let mut list: ReportAttachments = attachments();
    check_iterator(list.iter(), |item| item.to_string());
    check_iterator(list.iter_mut(), |item| item.to_string());
    let iterator: ReportAttachmentsIntoIter<SendSync> = attachments().into_iter();
    check_iterator(iterator, |item| item.to_owned_string());
    // Dropping an iterator drops the remaining attachments
    let mut iterator = attachments().into_iter();
    drop((iterator.next(), iterator));

    // All of the mutable references can be used at the same time
    let mut references = items_mut(list.iter_mut());
    for attachment in references.iter_mut().rev() {
        attachment.downcast_inner_mut::<String>().unwrap().push('!');
    }
    assert_eq!(references[0].to_string(), "a!");
    assert_eq!(references[2].to_string(), "c!");
    for mut attachment in &mut list {
        attachment.downcast_inner_mut::<String>().unwrap().push('?');
    }
    assert_eq!(items(list.iter())[1].to_string(), "b!?");
    for attachment in &list {
        assert!(attachment.to_string().ends_with("!?"));
    }
}

#[test]
fn collection_methods() {
    let mut list: ReportCollection<&str> = ReportCollection::with_capacity(5);
    assert!(list.is_empty());
    assert!(list.pop().is_none());
    assert!(list.capacity() >= 5);
    list.push(error("a"));
    list.reserve(20);
    assert!(list.capacity() >= 21);
    list.extend([error("b"), error("c")]);
    assert_eq!(list.len(), 3);
    assert!(!list.is_empty());
    assert_eq!(list.get(1).unwrap().current_context(), &"b");
    assert!(list.get(3).is_none());
    assert_eq!(list.pop().unwrap().current_context(), &"c");

    // Cloning does not copy the reports
    let clone: ReportCollection<&str> = list.clone();
    assert_eq!(clone.get(0).unwrap().strong_count(), 2);
    drop(list);
    assert_eq!(clone.get(0).unwrap().strong_count(), 1);

    assert!(ReportCollection::<&str>::new().is_empty());
    assert!(ReportCollection::<&str, SendSync>::new_sendsync().is_empty());
    assert!(ReportCollection::<&str, Local>::new_local().is_empty());
    assert!(ReportCollection::<&str, SendSync>::default().is_empty());
    assert!(ReportCollection::<&str, Local>::default().is_empty());
    assert_eq!(ReportCollection::from(vec![error("a")]).len(), 1);
}

#[test]
fn collection_from_iterators() {
    let typed: ReportCollection<&str> = collection();
    let mutable = || Report::new_sendsync_custom::<handlers::Display>("d");

    let mut list: ReportCollection<&str> = [mutable()].into_iter().collect();
    list.extend([mutable()]);
    list.extend(typed.iter());
    assert_eq!(list.len(), 5);
    let mut list: ReportCollection = [mutable()].into_iter().collect();
    list.extend([mutable()]);
    list.extend(typed.iter());
    assert_eq!(list.len(), 5);
    assert_eq!(typed.iter().collect::<ReportCollection<&str>>().len(), 3);
    assert_eq!(typed.iter().collect::<ReportCollection>().len(), 3);
}

#[test]
fn collection_conversions() {
    let typed: ReportCollection<&str> = collection();
    let dynamic: &ReportCollection = typed.as_dynamic();
    let first: ReportRef<'_, Dynamic, Cloneable> = dynamic.get(0).unwrap();
    assert_eq!(first.downcast_current_context::<&str>(), Some(&"a"));
    let local: &ReportCollection<&str, Local> = typed.as_local();
    assert_eq!(local.get(2).unwrap().current_context(), &"c");

    let dynamic: ReportCollection = typed.clone().into_dynamic();
    assert_eq!(dynamic.len(), 3);
    let local: ReportCollection<&str, Local> = typed.clone().into_local();
    assert_eq!(local.get(0).unwrap().current_context(), &"a");

    let _: ReportCollection<&str, Local> = typed.clone().into();
    let _: ReportCollection = typed.clone().into();
    let _: ReportCollection<Dynamic, Local> = typed.into();
    let _: ReportCollection<Dynamic, Local> = local.into();
    let _: ReportCollection<Dynamic, Local> = dynamic.into();
}

#[test]
fn collection_context() {
    let report: Report<&str> = collection().context("parent");
    assert_eq!(report.children().len(), 3);
    assert_eq!(
        report.current_context_handler_type_id(),
        TypeId::of::<handlers::Display>()
    );
    let report: Report<&str> = collection().context_custom::<handlers::Debug, _>("parent");
    assert_eq!(report.children().len(), 3);
    assert_eq!(
        report.current_context_handler_type_id(),
        TypeId::of::<handlers::Debug>()
    );
}

#[test]
fn collection_iterators() {
    fn items<'a>(
        iterator: ReportCollectionIter<'a, &'static str>,
    ) -> Vec<ReportRef<'a, &'static str, Cloneable>> {
        iterator.collect()
    }

    let list: ReportCollection<&str> = collection();
    check_iterator(list.iter(), |item| item.current_context().to_string());
    assert_eq!(items(list.iter())[1].current_context(), &"b");
    assert_eq!((&list).into_iter().len(), 3);
    let iterator: ReportCollectionIntoIter<&str> = list.into_iter();
    check_iterator(iterator, |item| item.current_context().to_string());
    // Dropping an iterator drops the remaining reports
    let mut iterator = collection().into_iter();
    drop((iterator.next(), iterator));
}

#[test]
fn collection_formatting() {
    let list: ReportCollection<&str> = collection();
    assert!(list.to_string().contains(" ● a\n"));
    assert!(format!("{list:?}").contains(" ● \"a\"\n"));
    let formatted = list.format_with(&DefaultReportFormatter::ASCII);
    assert!(formatted.to_string().contains("o  c\n"));
    assert!(format!("{formatted:?}").contains("o  \"c\"\n"));
}
