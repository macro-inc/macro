use super::*;

/// The fixed routing still picks the deck's entity: if the docs routing's
/// question changes, every case would silently run with the catalog only.
#[tokio::test]
async fn deck_requests_get_the_presentation_docs() {
    let docs = documentation(&EvalHost::user(), "Retitle the first slide.").await;

    assert!(docs.contains("### Presentation\n"), "{docs}");
    assert!(docs.contains("Presentation.applyEdits"), "{docs}");
}
