use super::*;
use crate::replay::golden_path;

#[test]
fn heldout_cases_load_apart_from_the_tuned_ones_and_have_no_goldens() {
    let decks = DeckSource::from_env();
    let tuned_cases: Vec<Case> = suite_paths()
        .unwrap()
        .iter()
        .flat_map(|p| load_suite(p).unwrap().cases)
        .collect();
    let tuned: Vec<&str> = tuned_cases.iter().map(|c| c.id.as_str()).collect();
    let tuned_decks: Vec<&str> = tuned_cases.iter().map(|c| c.deck.as_str()).collect();
    let heldout: Vec<Case> = heldout_suite_paths()
        .unwrap()
        .iter()
        .flat_map(|p| load_suite(p).unwrap().cases)
        .collect();
    assert!(heldout.len() >= 8, "{}", heldout.len());
    for case in &heldout {
        assert!(case.id.starts_with("heldout/"), "{}", case.id);
        assert!(
            !tuned.contains(&case.id.as_str()),
            "{} is also tuned",
            case.id
        );
        assert!(
            !tuned_decks.contains(&case.deck.as_str()),
            "{} uses a deck the tuned cases use",
            case.id
        );
        assert!(!golden_path(case).exists(), "{} has a golden", case.id);
        decks.read(&case.deck).unwrap();
    }
}
