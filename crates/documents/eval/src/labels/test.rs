use super::*;

#[test]
fn kappa_matches_hand_computed_values() {
    use Verdict::{Fail, Pass};
    assert_eq!(kappa(&[(Pass, Pass), (Fail, Fail)]), 1.0);
    // Agreement 0.5, chance 0.5: no better than chance.
    let k = kappa(&[(Pass, Pass), (Pass, Fail), (Fail, Pass), (Fail, Fail)]);
    assert!(k.abs() < 1e-9, "{k}");
    assert_eq!(kappa(&[]), 0.0);
}

#[test]
fn every_labelled_edit_applies_and_changes_a_slide() {
    let source = DeckSource::from_env();
    let set = load_labels().unwrap();
    assert!(set.items.len() >= 20, "{}", set.items.len());
    let mut ids = std::collections::HashSet::new();
    for item in &set.items {
        assert!(ids.insert(item.id.as_str()), "duplicate {}", item.id);
        assert_eq!(
            item.label == Verdict::Fail,
            !item.kinds.is_empty(),
            "{}: a fail names its kinds, a pass none",
            item.id
        );
        let (before, after) = decks(item, &source).unwrap();
        assert!(
            !changed_slides(&before, &after).unwrap().is_empty(),
            "{} changes nothing",
            item.id
        );
    }
}
