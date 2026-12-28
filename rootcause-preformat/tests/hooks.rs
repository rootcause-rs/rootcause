//! Tests that preformatting uses the installed hooks like a normal report.

use std::fmt;

use rootcause::{
    hooks::{
        Hooks,
        attachment_formatter::{AttachmentFormatterHook, AttachmentParent},
    },
    prelude::*,
    report_attachment::ReportAttachmentRef,
};
use rootcause_preformat::{PreformatAttachmentExt, PreformatReportExt};

struct Numbered;

impl AttachmentFormatterHook<u32> for Numbered {
    fn display(
        &self,
        attachment: ReportAttachmentRef<'_, u32>,
        parent: Option<AttachmentParent<'_>>,
        f: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        let index = parent.map(|parent| parent.attachment_index);
        write!(f, "{} at {index:?}", attachment.inner())
    }
}

#[test]
fn attachment_hook_gets_the_parent() {
    Hooks::new()
        .attachment_formatter::<u32, _>(Numbered)
        .install()
        .expect("hooks are already installed");

    let report: Report = report!("message").attach(5_u32).attach(6_u32);
    let preformatted = report.preformat();
    assert!(preformatted.to_string().contains("6 at Some(2)"));
    assert_eq!(preformatted.to_string(), report.to_string());

    // A single attachment has no parent
    let attachment = report.attachments().get(1).unwrap().preformat();
    assert_eq!(attachment.format_inner().to_string(), "5 at None");
}
