use super::*;

/// Macro's chat catalog as of this change (`ai_chat_core::CHAT_MODELS`).
const CATALOG: &[&str] = &[
    "anthropic/claude-sonnet-5-5",
    "anthropic/claude-opus-5-5",
    "anthropic/claude-haiku-5-5",
    "openai/gpt-6.3-astra",
    "openai/gpt-6.2-sol",
    "openai/gpt-6.1-terra",
    "openai/gpt-6-luna",
    "google/gemini-4-hydrogen",
];

#[test]
fn ids_read_as_channel_releases() {
    for (model, channel, version) in [
        (
            "anthropic/claude-sonnet-5-5",
            ModelChannel::Sonnet,
            vec![5, 5],
        ),
        (
            "claude-sonnet-4-5-20250929",
            ModelChannel::Sonnet,
            vec![4, 5],
        ),
        ("claude-sonnet-4-20250514", ModelChannel::Sonnet, vec![4]),
        ("claude-3-5-sonnet-latest", ModelChannel::Sonnet, vec![3, 5]),
        ("claude-3-opus-20240229", ModelChannel::Opus, vec![3]),
        (
            "anthropic/claude-haiku-4-5",
            ModelChannel::Haiku,
            vec![4, 5],
        ),
        ("openai/gpt-6.2-sol", ModelChannel::Sol, vec![6, 2]),
        ("openai/gpt-6.3-astra", ModelChannel::Astra, vec![6, 3]),
        ("openai/gpt-6.1-terra", ModelChannel::Terra, vec![6, 1]),
        ("gpt-5.6-terra", ModelChannel::Terra, vec![5, 6]),
        ("google/gemini-4-hydrogen", ModelChannel::Hydrogen, vec![4]),
        ("google/gemini-4-neon", ModelChannel::Neon, vec![4]),
        ("google/gemini-4-carbon", ModelChannel::Carbon, vec![4]),
    ] {
        assert_eq!(
            channel_of(model),
            Some(Membership { channel, version }),
            "{model}"
        );
    }
    for model in [
        "anthropic/claude-opus-4-8-unreleased",
        "openai/gpt-5-mini",
        "google/gemini-4-live",
        "openai/claude-sonnet-4-5",
        "fireworks/kimi-k3",
        "auto",
    ] {
        assert_eq!(channel_of(model), None, "{model}");
    }
}

#[test]
fn releases_below_the_provider_floor_are_retired() {
    for (model, channel) in [
        ("anthropic/claude-sonnet-4-5", ModelChannel::Sonnet),
        ("claude-sonnet-4-5-20250929", ModelChannel::Sonnet),
        ("claude-sonnet-4-0", ModelChannel::Sonnet),
        ("claude-3-7-sonnet-latest", ModelChannel::Sonnet),
        ("anthropic/claude-opus-4-1", ModelChannel::Opus),
        ("claude-opus-4-20250514", ModelChannel::Opus),
        ("claude-3-5-haiku-20241022", ModelChannel::Haiku),
        ("claude-3-haiku-20240307", ModelChannel::Haiku),
    ] {
        assert_eq!(provider_retired(model), Some(channel), "{model}");
    }
    for model in [
        "anthropic/claude-sonnet-4-6",
        "anthropic/claude-opus-4-5",
        "anthropic/claude-haiku-4-5",
        "anthropic/claude-sonnet-5-5",
        "openai/gpt-5.5",
        "openai/gpt-6.1-sol",
    ] {
        assert_eq!(provider_retired(model), None, "{model}");
    }
}

#[test]
fn a_selection_off_the_catalog_runs_on_its_channels_current_release() {
    for (model, current) in [
        ("anthropic/claude-sonnet-4-5", "anthropic/claude-sonnet-5-5"),
        ("anthropic/claude-opus-4-1", "anthropic/claude-opus-5-5"),
        (
            "anthropic/claude-3-5-haiku-latest",
            "anthropic/claude-haiku-5-5",
        ),
        ("anthropic/claude-haiku-4-5", "anthropic/claude-haiku-5-5"),
        ("openai/gpt-6.1-sol", "openai/gpt-6.2-sol"),
        ("openai/gpt-6-astra", "openai/gpt-6.3-astra"),
        ("openai/gpt-6.2-astra", "openai/gpt-6.3-astra"),
        ("openai/gpt-5.6-terra", "openai/gpt-6.1-terra"),
        ("openai/gpt-5.5", "openai/gpt-6.2-sol"),
        ("openai/gpt-5-mini", "openai/gpt-6-luna"),
        ("google/gemini-3.8-flash", "google/gemini-4-hydrogen"),
    ] {
        assert_eq!(current_model(model, CATALOG), current, "{model}");
    }
}

#[test]
fn catalog_and_channelless_models_stay_as_they_are() {
    for model in CATALOG {
        assert_eq!(current_model(model, CATALOG), *model);
    }
    for model in [
        "anthropic/claude-fable-5-1",
        "fireworks/kimi-k3",
        "google/gemini-4-neon",
        "auto",
    ] {
        assert_eq!(current_model(model, CATALOG), model);
    }
}

#[test]
fn the_latest_release_wins_and_an_alias_beats_its_snapshot() {
    let catalog = [
        "claude-sonnet-4-6",
        "claude-sonnet-5-5",
        "claude-sonnet-5",
        "claude-haiku-4-5-20251001",
        "claude-haiku-4-5",
    ];
    assert_eq!(
        latest_in_channel(ModelChannel::Sonnet, &catalog),
        Some("claude-sonnet-5-5")
    );
    assert_eq!(
        latest_in_channel(ModelChannel::Haiku, &catalog),
        Some("claude-haiku-4-5")
    );
    assert_eq!(latest_in_channel(ModelChannel::Opus, &catalog), None);
}
