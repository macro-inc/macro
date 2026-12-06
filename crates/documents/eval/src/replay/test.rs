use super::*;
use crate::cases::{DeckSource, LoadError, load_suite, suite_paths};

/// Every committed golden still replays, and its case's checks still pass.
#[tokio::test]
async fn goldens_replay_and_pass() {
    let decks = DeckSource::from_env();
    let mut replayed = 0;
    let mut failures = Vec::new();
    for path in suite_paths().unwrap() {
        for case in load_suite(&path).unwrap().cases {
            let Some(golden) = read_golden(&case).unwrap() else {
                continue;
            };
            // Local cases replay only where their decks are configured.
            let deck = match decks.read(&case.deck) {
                Ok(deck) => deck,
                Err(LoadError::NoLocalDecks(_)) => {
                    eprintln!("skipped {} (no PRESENTATION_EVAL_LOCAL_DECKS)", case.id);
                    continue;
                }
                Err(e) => panic!("{}: {e}", case.id),
            };
            match replay(&case, &golden, deck).await {
                Ok(results) => {
                    for r in results.iter().filter(|r| !r.passed) {
                        failures.push(format!("{}: {} {}", case.id, r.kind, r.detail));
                    }
                }
                Err(e) => failures.push(format!("{}: {e}", case.id)),
            }
            replayed += 1;
        }
    }
    assert!(replayed > 0, "no goldens found");
    assert!(failures.is_empty(), "{failures:#?}");
}

const KITCHEN_SINK: &[u8] =
    include_bytes!("../../../../pptx_engine/tests/corpus/generated/kitchen-sink-financial.pptx");

/// A case that retitles slide 1, with the edit the golden must reach.
fn retitle_case() -> (Case, serde_json::Value) {
    let deck = Deck::open(KITCHEN_SINK).unwrap();
    let slide = &deck.outline().slides[0];
    let title = slide
        .shapes
        .iter()
        .find(|s| s.placeholder.as_deref().is_some_and(|p| p.contains("itle")))
        .unwrap();
    let case: Case = serde_json::from_value(serde_json::json!({
        "id": "test/retitle",
        "deck": "generated/kitchen-sink-financial.pptx",
        "instruction": "Retitle slide 1.",
        "checks": [{"kind": "text", "slide": 1, "shape": {"id": title.id}, "equals": "Retitled"}]
    }))
    .unwrap();
    let edit = serde_json::json!({
        "documentId": DECK_ID,
        "operations": [{"op": "setText", "slide": slide.id, "shape": title.id, "text": "Retitled"}]
    });
    (case, edit)
}

fn edit_call(input: serde_json::Value, failed: bool) -> RecordedCall {
    RecordedCall {
        tool: "EditPresentation".to_owned(),
        input,
        failed,
    }
}

/// An edit on a slide that does not exist.
fn missing_slide_edit() -> serde_json::Value {
    serde_json::json!({
        "documentId": DECK_ID,
        "operations": [{"op": "setText", "slide": 999_999, "shape": 2, "text": "Nowhere"}]
    })
}

#[tokio::test]
async fn a_recorded_failure_the_model_recovered_from_replays() {
    let (case, edit) = retitle_case();
    let golden = Golden {
        model: "test".to_owned(),
        calls: vec![
            edit_call(missing_slide_edit(), true),
            edit_call(edit, false),
        ],
    };

    let results = replay(&case, &golden, KITCHEN_SINK.to_vec()).await.unwrap();

    assert!(results.iter().all(|r| r.passed), "{results:?}");
}

#[tokio::test]
async fn an_edit_that_now_fails_or_now_succeeds_fails_the_replay() {
    let (case, edit) = retitle_case();
    let now_fails = Golden {
        model: "test".to_owned(),
        calls: vec![edit_call(missing_slide_edit(), false)],
    };
    assert!(matches!(
        replay(&case, &now_fails, KITCHEN_SINK.to_vec()).await,
        Err(ReplayError::Call { index: 0, .. })
    ));
    let now_succeeds = Golden {
        model: "test".to_owned(),
        calls: vec![edit_call(edit, true)],
    };
    assert!(matches!(
        replay(&case, &now_succeeds, KITCHEN_SINK.to_vec()).await,
        Err(ReplayError::NowSucceeds { index: 0 })
    ));
}

#[tokio::test]
async fn a_copy_edit_is_checked_on_the_copy() {
    let (case, mut edit) = retitle_case();
    edit["saveAs"] = serde_json::json!({"name": "Retitled copy"});
    let golden = Golden {
        model: "test".to_owned(),
        calls: vec![edit_call(edit, false)],
    };

    let results = replay(&case, &golden, KITCHEN_SINK.to_vec()).await.unwrap();

    assert!(results.iter().all(|r| r.passed), "{results:?}");
}
