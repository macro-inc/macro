use crate::AgentError;
use crate::model::ModelChannel;
use crate::model::anthropic_prompt_layout::AnthropicPromptLayout;
use crate::model::router::*;
use crate::model::types::Model;
use crate::model::{PredefinedModel, ReasoningEffort};
use rig_core::providers::{anthropic, gemini, openai};

fn test_router() -> ModelRouter {
    let anthropic = anthropic::Client::builder()
        .api_key("test-anthropic-key")
        .http_client(AnthropicPromptLayout::default())
        .build()
        .unwrap();
    let openai = openai::Client::builder()
        .api_key("test-openai-key")
        .build()
        .unwrap();
    let compatible = openai::CompletionsClient::builder()
        .api_key("test-compatible-key")
        .base_url("http://localhost:11434/v1")
        .build()
        .unwrap();

    ModelRouter::new(anthropic, openai).with_openai_client("local", compatible)
}

#[test]
fn openai_provider_routes_to_responses() {
    let router = test_router();

    assert!(matches!(
        router.route("openai/gpt-5.5").unwrap(),
        RoutedModel::OpenAiResponses(_)
    ));
}

#[test]
fn unroutable_ids_fall_back_to_the_smart_model() {
    let router = test_router();

    // Ids stored before dynamic model routing (bare api names, semantic tier
    // names) and ids naming an unregistered provider are all unroutable. Each
    // must fail to route, then fall back to the known Smart model — and the
    // fallback must put the *bare* api id on the wire: a provider-qualified
    // `anthropic/...` string 404s on the Anthropic API.
    let unroutable = [
        "claude-opus-4-6", // bare api id of a retired model
        "claude-opus-4-8", // bare api id of a current model
        "smart",           // semantic tier name
        "",                // empty
        "unregistered-provider/some-model",
    ];

    let smart = Model::from(PredefinedModel::Smart);
    for id in unroutable {
        assert!(router.route(id).is_err(), "`{id}` should not route");

        let Ok(RoutedModel::Anthropic(fallback)) = router.route_or_default(id) else {
            panic!("`{id}` fallback should be native Anthropic");
        };
        let wire_id = fallback.completion().model;
        assert_eq!(
            wire_id,
            smart.name(),
            "`{id}` must fall back to the Smart model's bare api id, got `{wire_id}`"
        );
    }
}

#[test]
fn releases_their_provider_retired_are_refused_before_any_request() {
    let router = test_router();

    for (id, channel) in [
        ("anthropic/claude-sonnet-4-5", ModelChannel::Sonnet),
        ("anthropic/claude-sonnet-4-5-20250929", ModelChannel::Sonnet),
        ("anthropic/claude-opus-4-1", ModelChannel::Opus),
        ("anthropic/claude-3-5-haiku-latest", ModelChannel::Haiku),
    ] {
        let Err(err) = router.route(id) else {
            panic!("`{id}` should be refused");
        };
        assert!(
            matches!(&err, AgentError::RetiredModel { model, channel: c } if model == id && *c == channel),
            "`{id}`: {err:?}"
        );
        assert!(err.to_string().contains(id), "{err}");
    }

    // Still served upstream, so routed: a release Macro's catalog dropped,
    // and current ones.
    for id in [
        "anthropic/claude-haiku-4-5",
        "anthropic/claude-opus-4-5",
        "anthropic/claude-sonnet-5-5",
        "openai/gpt-5-mini",
    ] {
        assert!(router.route(id).is_ok(), "`{id}` should route");
    }
}

#[test]
fn registered_openai_compatible_provider_routes_to_chat_completions() {
    let router = test_router();

    assert!(matches!(
        router.route("local/llama-3.3-70b").unwrap(),
        RoutedModel::OpenAiChatCompletions(_)
    ));
}

#[test]
fn fireworks_provider_routes_to_chat_completions() {
    let router = test_router().with_openai_client(
        "fireworks",
        openai::CompletionsClient::builder()
            .api_key("test-fireworks-key")
            .base_url("https://api.fireworks.ai/inference/v1")
            .build()
            .unwrap(),
    );

    let routed = router.route("fireworks/kimi-k3").unwrap();
    assert!(matches!(routed, RoutedModel::OpenAiChatCompletions(_)));
    assert_eq!(routed.provider(), "fireworks");
    assert_eq!(routed.model_name(), "kimi-k3");
}

#[test]
fn google_provider_routes_to_native_gemini() {
    let router = test_router().with_gemini_client(
        gemini::Client::builder()
            .api_key("test-google-key")
            .build()
            .unwrap(),
    );

    let routed = router.route("google/gemini-3.8-flash").unwrap();
    assert!(matches!(routed, RoutedModel::Gemini(_)));
    assert_eq!(routed.provider(), "google");
    assert_eq!(routed.model_name(), "gemini-3.8-flash");
}

#[test]
fn google_provider_without_a_client_is_unroutable() {
    assert!(test_router().route("google/gemini-3.8-flash").is_err());
}

#[test]
fn gemini_4_frontier_never_falls_back_to_the_shared_clients() {
    let shared = gemini::Client::builder()
        .api_key("fixture-shared")
        .build()
        .unwrap();
    let router = test_router().with_gemini_client(shared);
    for id in [crate::GEMINI_4_NEON, crate::GEMINI_4_CARBON] {
        assert!(matches!(
            router.route_or_default(id),
            Err(crate::AgentError::UnknownModel(_))
        ));
    }
    assert!(router.route("google/ignored/../gemini-4-neon").is_err());
    assert!(router.route("google/gemini-4-%6eeon").is_err());
    let frontier = gemini::Client::builder()
        .api_key("fixture-frontier")
        .build()
        .unwrap();
    let neon_only = router
        .clone()
        .with_gemini_4_client(frontier.clone(), &[crate::GEMINI_4_NEON]);
    assert!(neon_only.route_or_default(crate::GEMINI_4_NEON).is_ok());
    assert!(neon_only.route_or_default(crate::GEMINI_4_CARBON).is_err());
    let router =
        router.with_gemini_4_client(frontier, &[crate::GEMINI_4_NEON, crate::GEMINI_4_CARBON]);
    for (id, slug) in [
        (crate::GEMINI_4_NEON, "gemini-4-neon"),
        (crate::GEMINI_4_CARBON, "gemini-4-carbon"),
        ("google/gemini-4-hydrogen", "gemini-4-hydrogen"),
        ("google/gemini-3.8-flash", "gemini-3.8-flash"),
    ] {
        let routed = router.route_or_default(id).unwrap();
        assert!(matches!(routed, RoutedModel::Gemini(_)));
        assert_eq!(routed.model_name(), slug);
    }
}

#[test]
fn selected_effort_is_mapped_to_each_provider_request_shape() {
    let router = test_router();

    let RoutedModel::Anthropic(anthropic) = router.route("anthropic/claude-sonnet-5-5").unwrap()
    else {
        panic!("sonnet should use the native Anthropic client");
    };
    let params = anthropic
        .thinking_params(Some(ReasoningEffort::Low))
        .expect("sonnet supports thinking and effort");
    assert_eq!(params["thinking"]["type"], "adaptive");
    assert_eq!(params["output_config"]["effort"], "low");

    let RoutedModel::OpenAiResponses(openai) = router.route("openai/gpt-5.5").unwrap() else {
        panic!("GPT-5.5 should use OpenAI Responses");
    };
    let params = openai
        .thinking_params(Some(ReasoningEffort::Medium))
        .expect("GPT-5.5 supports reasoning effort");
    assert_eq!(params["reasoning"]["effort"], "medium");
}

#[test]
fn unsupported_anthropic_models_do_not_receive_effort() {
    let router = test_router();
    let RoutedModel::Anthropic(haiku) = router.route("anthropic/claude-haiku-4-5").unwrap() else {
        panic!("haiku should use the native Anthropic client");
    };

    let params = haiku
        .thinking_params(Some(ReasoningEffort::Low))
        .expect("haiku retains its thinking configuration");
    assert!(params.get("output_config").is_none());
}

#[test]
fn native_effort_profiles_preserve_defaults_and_provider_boundaries() {
    let router = test_router();
    let RoutedModel::OpenAiResponses(mini) = router.route("openai/gpt-5-mini").unwrap() else {
        panic!("Responses");
    };
    assert_eq!(
        mini.thinking_params(Some(ReasoningEffort::Default))
            .unwrap()["reasoning"]["effort"],
        "low"
    );
    assert_eq!(
        mini.thinking_params(Some(ReasoningEffort::Minimal))
            .unwrap()["reasoning"]["effort"],
        "minimal"
    );
    assert!(ReasoningEffort::supported("compatible/gpt-5-mini").is_empty());
    assert!(ReasoningEffort::supported("anthropic/claude-haiku-4-5").is_empty());
    // Retired Anthropic ids are no longer offered, so they advertise no effort.
    assert!(ReasoningEffort::supported("anthropic/claude-sonnet-5").is_empty());
    assert!(ReasoningEffort::supported("anthropic/claude-opus-5").is_empty());
    assert!(ReasoningEffort::supported("openai/unknown").is_empty());
    let gemini_shared = gemini::Client::builder()
        .api_key("test-gemini-key")
        .build()
        .unwrap();
    let gemini_frontier = gemini::Client::builder()
        .api_key("test-gemini-4-key")
        .build()
        .unwrap();
    let router = router
        .with_gemini_client(gemini_shared)
        .with_gemini_4_client(
            gemini_frontier,
            &[crate::GEMINI_4_NEON, crate::GEMINI_4_CARBON],
        );
    assert!(ReasoningEffort::supported("google/unknown").is_empty());
    for model in [
        "anthropic/claude-sonnet-5-5",
        "anthropic/claude-opus-5-5",
        "openai/gpt-5.5",
        "openai/gpt-5-mini",
        "openai/gpt-6.2-sol",
        "openai/gpt-6-luna",
        "openai/gpt-6.1-terra",
        "anthropic/claude-haiku-5-5",
        "openai/gpt-6.3-astra",
        "google/gemini-3.8-flash",
        "google/gemini-4-hydrogen",
        crate::GEMINI_4_NEON,
        crate::GEMINI_4_CARBON,
    ] {
        assert!(!ReasoningEffort::supported(model).is_empty(), "{model}");
        for effort in ReasoningEffort::supported(model) {
            let params = match router.route(model).unwrap() {
                RoutedModel::Anthropic(model) => model.thinking_params(Some(*effort)).unwrap(),
                RoutedModel::Gemini(model) => model.thinking_params(Some(*effort)).unwrap(),
                RoutedModel::OpenAiResponses(model) => {
                    model.thinking_params(Some(*effort)).unwrap()
                }
                _ => panic!("native model"),
            };
            if *effort != ReasoningEffort::Default {
                let actual = if model.starts_with("anthropic/") {
                    &params["output_config"]["effort"]
                } else if model.starts_with("google/") {
                    &params["generationConfig"]["thinkingConfig"]["thinkingLevel"]
                } else {
                    &params["reasoning"]["effort"]
                };
                assert_eq!(actual, effort.as_str(), "{model}");
            } else if model.starts_with("anthropic/") {
                assert!(params.get("output_config").is_none());
            } else if model.starts_with("google/") {
                assert!(
                    params["generationConfig"]["thinkingConfig"]
                        .get("thinkingLevel")
                        .is_none()
                );
            }
        }
    }
}

#[test]
fn brief_structured_answers_lower_only_gemini_thinking() {
    use crate::structured_output::CompletionThinking;
    let gemini = gemini::Client::builder()
        .api_key("test-gemini-key")
        .build()
        .unwrap();
    let router = test_router().with_gemini_client(gemini);
    let params = |model: &str, thinking: CompletionThinking| {
        thinking.params_for(&router.route_or_default(model).unwrap())
    };
    assert_eq!(
        params("google/gemini-3.8-flash", CompletionThinking::Low),
        Some(serde_json::json!({
            "generationConfig": { "thinkingConfig": { "thinkingLevel": "low" } }
        }))
    );
    assert_eq!(
        params("google/gemini-3.8-flash", CompletionThinking::Default),
        None
    );
    assert_eq!(
        params("anthropic/claude-sonnet-5-5", CompletionThinking::Low),
        None
    );
}

#[test]
fn haiku_5_5_thinks_adaptively_and_takes_effort() {
    let router = test_router();
    let RoutedModel::Anthropic(haiku) = router.route("anthropic/claude-haiku-5-5").unwrap() else {
        panic!("haiku should use the native Anthropic client");
    };
    let params = haiku
        .thinking_params(Some(ReasoningEffort::Low))
        .expect("Haiku 5.5 supports thinking and effort");
    assert_eq!(params["thinking"]["type"], "adaptive");
    assert!(params["thinking"].get("budget_tokens").is_none());
    assert_eq!(params["output_config"]["effort"], "low");
}

#[test]
fn luna_defaults_to_low_effort_like_the_mini_it_replaces() {
    let router = test_router();
    let RoutedModel::OpenAiResponses(luna) = router.route("openai/gpt-6-luna").unwrap() else {
        panic!("GPT-6 Luna should use OpenAI Responses");
    };
    assert_eq!(
        luna.thinking_params(Some(ReasoningEffort::Default))
            .unwrap()["reasoning"]["effort"],
        "low"
    );
    assert_eq!(
        luna.thinking_params(Some(ReasoningEffort::None)).unwrap()["reasoning"]["effort"],
        "none"
    );
    let RoutedModel::OpenAiResponses(sol) = router.route("openai/gpt-6.2-sol").unwrap() else {
        panic!("GPT-6.2 Sol should use OpenAI Responses");
    };
    // GPT-6.2 Sol rejects `none`, so it is never sent.
    assert_eq!(
        sol.thinking_params(Some(ReasoningEffort::None)).unwrap()["reasoning"]["effort"],
        "high"
    );
}
