//! Tests that names used inside the macros do not affect the arguments.

use std::{any::TypeId, rc::Rc};

use rootcause::{
    markers::Local, prelude::*, report_attachment, report_attachment::ReportAttachment,
};

#[derive(Debug, PartialEq)]
struct Wrap(u32);

impl Wrap {
    /// Has the same name as a method used by the macros
    #[allow(dead_code)]
    fn thread_safety(&self) {}
}

fn macro_helper_new_report(value: u32) -> u32 {
    value
}

#[test]
fn names_in_arguments_refer_to_the_callers_items() {
    let report: Report<Wrap> = report!(Wrap(3));
    assert_eq!(report.current_context(), &Wrap(3));

    let report: Report<u32> = report!(macro_helper_new_report(4));
    assert_eq!(report.current_context(), &4);

    let attachment: ReportAttachment<Wrap> = report_attachment!(Wrap(5));
    assert_eq!(attachment.inner(), &Wrap(5));
}

#[test]
fn handler_and_thread_safety_are_still_inferred() {
    let report: Report<Rc<u32>, markers::Mutable, Local> = report!(Rc::new(1));
    assert_eq!(
        report.current_context_handler_type_id(),
        TypeId::of::<handlers::Display>()
    );
    let report: Report<Wrap> = report!(Wrap(3));
    assert_eq!(
        report.current_context_handler_type_id(),
        TypeId::of::<handlers::Debug>()
    );
}
