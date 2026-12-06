use super::*;

#[test]
fn costs_come_from_the_seeded_prices() {
    let c = cost("google/gemini-4-hydrogen", 1_000_000, 100_000).unwrap();
    assert!((c - (1.5 + 0.75)).abs() < 1e-9, "{c}");
    assert!(
        cost("anthropic/claude-opus-5-5", 0, 1_000_000).is_some_and(|c| (c - 20.0).abs() < 1e-9)
    );
    assert_eq!(cost("someone/unknown", 10, 10), None);
}

#[test]
fn the_default_model_follows_the_native_agent() {
    assert_eq!(
        default_model(),
        agent::auto_model::resolve(agent::auto_model::AUTO_MODEL)
    );
    assert_ne!(default_model(), agent::auto_model::AUTO_MODEL);
}
