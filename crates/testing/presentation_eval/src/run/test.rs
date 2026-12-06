use super::*;

#[test]
fn costs_come_from_the_seeded_prices() {
    let call = Billed {
        input: 1_000_000,
        output: 100_000,
        cache_read: 1_000_000,
        cache_write: 0,
    };
    let c = cost("google/gemini-4-hydrogen", &[call]).unwrap();
    assert!((c - (1.5 + 0.75 + 0.075)).abs() < 1e-9, "{c}");
    let write = Billed {
        input: 0,
        output: 1_000_000,
        cache_read: 0,
        cache_write: 1_000_000,
    };
    let c = cost("anthropic/claude-opus-5-5", &[write]).unwrap();
    assert!((c - 25.0).abs() < 1e-9, "{c}");
    assert_eq!(cost("someone/unknown", &[]), None);
}

#[test]
fn the_default_model_follows_the_native_agent() {
    assert_eq!(
        default_model(),
        agent_loop::auto_model::resolve(agent_loop::auto_model::AUTO_MODEL)
    );
    assert_ne!(default_model(), agent_loop::auto_model::AUTO_MODEL);
}
