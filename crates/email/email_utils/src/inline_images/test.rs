use super::{inline_content_ids, is_shown_inline};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    case: String,
    html: Option<String>,
    content_id: Option<String>,
    shown_inline: bool,
}

/// The web thread's test runs the same cases, so the stored answer matches
/// the attachment list the thread shows.
#[test]
fn matches_the_web_threads_cases() {
    let cases: Vec<Case> = serde_json::from_str(include_str!(
        "../../../../../apps/web/src/features/email-message/core/inline-images-cases.json"
    ))
    .expect("inline-images-cases.json is JSON");
    assert!(!cases.is_empty());

    for case in cases {
        let inline = inline_content_ids(case.html.as_deref().unwrap_or_default());
        assert_eq!(
            is_shown_inline(case.content_id.as_deref(), &inline),
            case.shown_inline,
            "{}",
            case.case
        );
    }
}
