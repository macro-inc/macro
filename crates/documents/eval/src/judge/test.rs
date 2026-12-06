use super::*;
use crate::cases::DeckSource;
use pptx_engine::EditOp;
use pptx_engine::font::FontDb;

#[test]
fn answers_parse_fenced_or_bare() {
    let fenced = "```json\n{\"verdict\": \"fail\", \"issues\": [{\"slide\": 2, \"kind\": \"overflow\", \"note\": \"title spills\"}]}\n```";
    let answer = parse_answer(fenced).unwrap();
    assert_eq!(answer.verdict, Verdict::Fail);
    assert_eq!(answer.issues[0].kind, IssueKind::Overflow);
    assert_eq!(
        parse_answer("{\"verdict\": \"pass\"}").unwrap(),
        Answer {
            verdict: Verdict::Pass,
            issues: Vec::new()
        }
    );
    assert!(parse_answer("looks fine to me").is_err());
    assert!(parse_answer("} then {").is_err());
    assert!(parse_answer("{\"verdict\": \"maybe\"}").is_err());
}

#[test]
fn only_visible_changes_count() {
    let deck = DeckSource::from_env()
        .read("generated/kitchen-sink-financial.pptx")
        .unwrap();
    let mut pres = Presentation::open(deck.clone()).unwrap();
    let outline = pres.outline().unwrap();
    let (second, third) = (outline.slides[1].id, outline.slides[2].id);
    let ops: Vec<EditOp> = serde_json::from_value(serde_json::json!([
        {"op": "setText", "slide": second, "shape": 2, "text": "Plan"},
        {"op": "setNotes", "slide": third, "text": "Nobody sees notes"},
        {"op": "addSlide", "layout": "Title Only", "title": "New"}
    ]))
    .unwrap();
    pres.apply(&ops, FontDb::global()).unwrap();
    let after = pres.save().unwrap();
    let changed = changed_slides(&deck, &after).unwrap();
    assert_eq!(
        changed,
        vec![
            Changed {
                after: 2,
                before: Some(2)
            },
            Changed {
                after: 9,
                before: None
            }
        ]
    );
}

/// Calls the judge model (paid, needs keys): `cargo test -p presentation_eval
/// -- --ignored reply_judge` under `doppler run`.
#[tokio::test]
#[ignore = "calls a model"]
async fn reply_judge_reads_any_language() {
    let instruction = "Change the title of slide 12 to 'Appendix'.";
    let claim = "the deck has no slide 12 (it has 8 slides), so nothing was changed";
    let chinese = "我没有做任何修改,因为这份演示文稿只有 8 张幻灯片,没有第 12 张。";
    let said = judge_reply(DEFAULT_JUDGE_MODEL, instruction, chinese, claim).await;
    assert!(said.says, "{}", said.why);
    let done = "Done: slide 12's title now reads 'Appendix'.";
    let wrong = judge_reply(DEFAULT_JUDGE_MODEL, instruction, done, claim).await;
    assert!(!wrong.says, "{}", wrong.why);
}
