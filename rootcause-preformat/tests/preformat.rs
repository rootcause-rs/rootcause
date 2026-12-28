//! Tests what a preformatted report keeps.

use std::{any::TypeId, io};

use rootcause::{markers::Cloneable, prelude::*};
use rootcause_preformat::{
    ContextTransformNestedExt, PreformatAttachmentExt, PreformatReportExt, PreformattedAttachment,
    PreformattedContext,
};

fn report() -> Report {
    report!(io::Error::other("cause"))
        .attach("attachment")
        .context("context")
        .into_dynamic()
}

fn check(preformatted: Report<PreformattedContext>, original: &Report) {
    assert_eq!(preformatted.to_string(), original.to_string());
    assert_eq!(format!("{preformatted:?}"), format!("{original:?}"));
    assert_eq!(preformatted.children().len(), 1);
    let preformatted: Report = preformatted.into_dynamic();
    assert_eq!(preformatted.iter_downcast_context::<io::Error>().count(), 0);
    let contexts = preformatted.iter_downcast_context::<PreformattedContext>();
    assert_eq!(contexts.count(), 2);
}

#[test]
fn all_report_types() {
    let mut original: Report = report();
    check(original.preformat(), &original);
    check(original.as_ref().preformat(), &original);
    let from_mut = original.as_mut().preformat();
    check(from_mut, &original);

    let cloneable: Report<_, Cloneable> = report().into_cloneable();
    let mut preformatted: Report<PreformattedContext> = cloneable.preformat();
    preformatted.attachments_mut().push("new".into());
    assert_eq!(preformatted.attachments().len(), 2);
    assert_eq!(cloneable.attachments().len(), 1);
}

#[test]
fn attachments() {
    let original: Report = report!("report").attach(5_u32);
    let preformatted = original.preformat();
    let attachment = preformatted.attachments().get(1).unwrap();
    let attachment: &PreformattedAttachment = attachment.downcast_inner().unwrap();
    assert_eq!(attachment.original_type_id(), TypeId::of::<u32>());

    let single = original.attachments().get(1).unwrap().preformat();
    assert_eq!(single.inner().original_type_id(), TypeId::of::<u32>());
}

#[test]
fn nested_transformation_of_a_result() {
    let result: Result<(), Report<&str>> =
        Err(Report::new_sendsync_custom::<handlers::Display>("cause"));
    let report: Report<String> = result
        .context_transform_nested(|cause| format!("new context for {cause}"))
        .unwrap_err();
    let output = report.to_string();
    assert!(output.contains("● new context for cause\n"));
    assert!(output.contains("● cause\n"));
}
