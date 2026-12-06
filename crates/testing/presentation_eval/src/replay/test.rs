use super::*;
use crate::cases::{DeckSource, load_suite, suite_paths};

/// Every committed golden still replays, and its case's checks still pass.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn goldens_replay_and_pass() {
    let decks = DeckSource::from_env();
    let mut replayed = 0;
    let mut failures = Vec::new();
    for path in suite_paths().unwrap() {
        for case in load_suite(&path).unwrap().cases {
            let golden_file = golden_path(&case);
            let Ok(text) = std::fs::read_to_string(&golden_file) else {
                continue;
            };
            let golden: Golden = serde_json::from_str(&text).unwrap();
            let deck = decks.read_case(&case).unwrap();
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
