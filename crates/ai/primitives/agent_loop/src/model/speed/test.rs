use super::*;

#[test]
fn premium_speeds_are_model_specific() {
    assert!(ModelSpeed::Ultrafast.supported("openai/gpt-6.2-sol"));
    assert!(ModelSpeed::Priority.supported("openai/gpt-6.3-astra"));
    assert!(ModelSpeed::Priority.supported("openai/gpt-6.2-sol"));
    // GPT-6.3 Astra has no Ultrafast tier.
    assert_eq!(
        ModelSpeed::offered("openai/gpt-6.3-astra"),
        [ModelSpeed::Standard, ModelSpeed::Priority]
    );
    assert_eq!(
        ModelSpeed::offered("openai/gpt-6.2-sol"),
        [
            ModelSpeed::Standard,
            ModelSpeed::Priority,
            ModelSpeed::Ultrafast
        ]
    );
    assert!(!ModelSpeed::Fast.supported("anthropic/claude-opus-5-5"));
    assert!(ModelSpeed::Fast.billable("anthropic/claude-opus-5-5"));
    for model in [
        "openai/gpt-6-sol",
        "openai/gpt-6.1-terra",
        "anthropic/claude-opus-5-5",
        "anthropic/claude-sonnet-5-5",
        "google/gemini-3.8-flash",
    ] {
        assert!(!ModelSpeed::Fast.supported(model));
        assert!(!ModelSpeed::Ultrafast.supported(model));
        assert!(!ModelSpeed::Priority.supported(model));
        assert!(ModelSpeed::Standard.supported(model));
    }
}

#[test]
fn speed_preserves_reasoning_parameters() {
    let mut params = serde_json::json!({"reasoning": {"effort": "high"}});
    ModelSpeed::Ultrafast.apply("openai/gpt-6.2-sol", &mut params);
    assert_eq!(params["reasoning"]["effort"], "high");
    assert_eq!(params["service_tier"], "ultrafast");
    ModelSpeed::Priority.apply("openai/gpt-6.2-sol", &mut params);
    assert_eq!(params["reasoning"]["effort"], "high");
    assert_eq!(params["service_tier"], "priority");
    ModelSpeed::Standard.apply("openai/gpt-6.2-sol", &mut params);
    assert_eq!(params["service_tier"], "default");
    let mut withheld = serde_json::json!({});
    ModelSpeed::Fast.apply("anthropic/claude-opus-5-5", &mut withheld);
    assert!(withheld.get("speed").is_none());
}
