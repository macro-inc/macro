use super::*;
use crate::models::CHAT_MODELS;
use agent_loop::{current_model as current_in, line_of};

const SONNET_5_5: &str = "anthropic/claude-sonnet-5-5";
const OPUS_5_5: &str = "anthropic/claude-opus-5-5";
const HAIKU_5_5: &str = "anthropic/claude-haiku-5-5";
const GEMINI_HYDROGEN: &str = "google/gemini-4-hydrogen";
const GEMINI_3_8_FLASH: &str = "google/gemini-3.8-flash";
const GPT_6_2_SOL: &str = "openai/gpt-6.2-sol";
const GPT_6_LUNA: &str = "openai/gpt-6-luna";
const HAIKU_4_5: &str = "anthropic/claude-haiku-4-5";
const SONNET_5: &str = "anthropic/claude-sonnet-5";
const OPUS_5: &str = "anthropic/claude-opus-5";
const FABLE_5_1: &str = "anthropic/claude-fable-5-1";

#[test]
fn free_user_only_has_the_free_model() {
    let svc = ModelAccessServiceImpl;
    assert_eq!(svc.best_model(false), FREE_MODEL);
    assert!(svc.has_access(false, FREE_MODEL));
    assert_eq!(FREE_MODEL, GEMINI_HYDROGEN);
    assert!(svc.has_access(false, GEMINI_HYDROGEN));
    assert!(!svc.has_access(false, HAIKU_5_5));
    assert!(!svc.has_access(false, "unknown/model"));
    assert!(!svc.has_access(false, OPUS_5_5));
    assert!(!svc.has_access(false, SONNET_5_5));
    assert!(!svc.has_access(false, GPT_6_2_SOL));
}

#[test]
fn professional_user_has_everything() {
    let svc = ModelAccessServiceImpl;
    assert_eq!(svc.best_model(true), SONNET_5_5);
    for model in CHAT_MODELS {
        assert!(svc.has_access(true, model), "{model}");
    }
}

#[test]
fn only_the_current_anthropic_generation_is_offered() {
    let anthropic: Vec<&str> = CHAT_MODELS
        .iter()
        .copied()
        .filter(|model| model.starts_with("anthropic/"))
        .collect();
    assert_eq!(anthropic, [SONNET_5_5, OPUS_5_5, HAIKU_5_5]);
    for retired in [SONNET_5, OPUS_5, FABLE_5_1, HAIKU_4_5] {
        assert!(!CHAT_MODELS.contains(&retired), "{retired} is retired");
    }
    assert!(CHAT_MODELS.contains(&PAID_DEFAULT_MODEL));
    assert!(CHAT_MODELS.contains(&FREE_MODEL));
}

#[test]
fn only_the_current_openai_generation_is_offered() {
    let openai: Vec<&str> = CHAT_MODELS
        .iter()
        .copied()
        .filter(|model| model.starts_with("openai/"))
        .collect();
    assert_eq!(
        openai,
        [
            "openai/gpt-6.3-astra",
            GPT_6_2_SOL,
            "openai/gpt-6.1-terra",
            GPT_6_LUNA
        ]
    );
}

fn current_model(model: &str) -> &str {
    current_in(model, CHAT_MODELS)
}

#[test]
fn every_offered_model_is_its_channels_current_release() {
    for model in CHAT_MODELS {
        assert_eq!(current_model(model), *model);
        if let Some(channel) = line_of(model) {
            assert_eq!(
                agent_loop::latest_in_channel(channel, CHAT_MODELS),
                Some(*model),
                "{model} is not the newest {channel} offered"
            );
        }
    }
}

#[test]
fn a_release_off_the_catalog_runs_on_an_offered_one() {
    assert_eq!(current_model(HAIKU_4_5), HAIKU_5_5);
    assert_eq!(current_model("anthropic/claude-sonnet-4-5"), SONNET_5_5);
    assert_eq!(current_model("anthropic/claude-opus-4-1"), OPUS_5_5);
    assert_eq!(current_model("openai/gpt-6.1-sol"), GPT_6_2_SOL);
    assert_eq!(current_model("openai/gpt-6-astra"), "openai/gpt-6.3-astra");
    assert_eq!(current_model("openai/gpt-5-mini"), GPT_6_LUNA);
    assert_eq!(current_model(GEMINI_3_8_FLASH), GEMINI_HYDROGEN);
}

#[test]
fn channelless_models_are_kept() {
    assert_eq!(current_model("fireworks/kimi-k3"), "fireworks/kimi-k3");
    assert_eq!(current_model("auto"), "auto");
}
