use std::num::NonZeroUsize;
use std::path::Path;

use agent_loop::structured_output::{DynamicSchema, dynamic_structured_completion};
use agent_loop::{Message, PredefinedModel};
use anyhow::{Context as _, Result};
use serde_json::json;
use tracing::Subscriber;
use tracing_subscriber::{
    EnvFilter, Layer as _, filter::filter_fn, fmt::MakeWriter, layer::SubscriberExt as _,
};

use crate::core::{
    FileStore, PairOracle, PairVerifier, Scenario, SynthPair, VERIFY_SYSTEM_PROMPT,
    generate_system_prompt, generate_user_prompt, mine_system_prompt, mine_user_prompt,
    parse_duplicate_verdict, parse_mined_pairs, parse_synthetic_pairs, verify_user_prompt,
};

#[cfg(test)]
mod test;

/// The model that proposes pairs. Strong, so proposals are high quality.
const ORACLE: PredefinedModel = PredefinedModel::Smart;
/// The model that verifies labels. Different from the oracle (independent) and
/// from the Haiku judge under test.
const VERIFIER: PredefinedModel = PredefinedModel::Sonnet4_6;

/// No-op usage recorder: this local eval tool must not write ai_usage rows anywhere.
struct NoopRecorder;

impl ai_usage_core::UsageRecorder for NoopRecorder {
    fn record(&self, _event: ai_usage_core::UsageEvent) {}
}

/// Model router adapter implementing both the oracle and independent verifier ports.
pub(super) struct ModelRouterClient;

impl PairOracle for ModelRouterClient {
    async fn propose_synthetic(
        &self,
        scenario: &Scenario,
        count: NonZeroUsize,
    ) -> Result<Vec<SynthPair>> {
        let system = generate_system_prompt(scenario);
        let schema = DynamicSchema {
            name: "TaskPairs".to_string(),
            description: Some("A list of task pairs for the scenario.".to_string()),
            schema: json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["pairs"],
                "properties": {
                    "pairs": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["a_title", "a_body", "b_title", "b_body"],
                            "properties": {
                                "a_title": {"type": "string"},
                                "a_body": {"type": "string"},
                                "b_title": {"type": "string"},
                                "b_body": {"type": "string"}
                            }
                        }
                    }
                }
            }),
        };

        let value = dynamic_structured_completion(
            ORACLE,
            &system,
            vec![Message::user(generate_user_prompt(count))],
            schema,
            &NoopRecorder,
            ai_usage_core::UsageContext::system(ai_usage_core::AiFeature::Automation),
        )
        .await
        .map_err(|_| anyhow::anyhow!("oracle model call failed for scenario {}", scenario.key))?;

        Ok(parse_synthetic_pairs(&value))
    }

    async fn propose_mined(
        &self,
        scenario: &Scenario,
        count: NonZeroUsize,
        catalog: &str,
    ) -> Result<Vec<(String, String)>> {
        let system = mine_system_prompt(scenario);
        let schema = DynamicSchema {
            name: "MinedPairs".to_string(),
            description: Some("Ids of existing task pairs fitting the scenario.".to_string()),
            schema: json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["pairs"],
                "properties": {
                    "pairs": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["a_id", "b_id"],
                            "properties": {
                                "a_id": {"type": "string"},
                                "b_id": {"type": "string"}
                            }
                        }
                    }
                }
            }),
        };

        let value = dynamic_structured_completion(
            ORACLE,
            &system,
            vec![Message::user(mine_user_prompt(catalog, count))],
            schema,
            &NoopRecorder,
            ai_usage_core::UsageContext::system(ai_usage_core::AiFeature::Automation),
        )
        .await
        .map_err(|_| anyhow::anyhow!("oracle model call failed for scenario {}", scenario.key))?;

        Ok(parse_mined_pairs(&value))
    }
}

impl PairVerifier for ModelRouterClient {
    async fn verify_is_duplicate(&self, a: &str, b: &str) -> Option<bool> {
        let schema = DynamicSchema {
            name: "DuplicateVerdict".to_string(),
            description: Some("Whether two tasks are duplicates.".to_string()),
            schema: json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["is_duplicate"],
                "properties": { "is_duplicate": { "type": "boolean" } }
            }),
        };

        let value = dynamic_structured_completion(
            VERIFIER,
            VERIFY_SYSTEM_PROMPT,
            vec![Message::user(verify_user_prompt(a, b))],
            schema,
            &NoopRecorder,
            ai_usage_core::UsageContext::system(ai_usage_core::AiFeature::Automation),
        )
        .await
        .inspect_err(|_| {
            tracing::debug!(stage = "verify", "verifier model call failed");
        })
        .ok()?;

        parse_duplicate_verdict(&value)
    }
}

/// Local filesystem adapter for reading and writing fixture JSON files.
pub(super) struct FsFileStore;

impl FileStore for FsFileStore {
    fn read(&self, path: &Path) -> Result<Vec<u8>> {
        std::fs::read(path).with_context(|| format!("read {}", path.display()))
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        std::fs::write(path, bytes).with_context(|| format!("write {}", path.display()))
    }
}

/// Configure tracing with an independent allowlist for this binary's events,
/// preventing third-party HTTP/model SDK logs from leaking credentials or bodies.
pub(super) fn subscriber(
    cli_target: &'static str,
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    let cli_only = filter_fn(move |metadata| {
        let target = metadata.target();
        target == cli_target
            || target
                .strip_prefix(cli_target)
                .is_some_and(|rest| rest.starts_with("::"))
    });

    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_filter(operator_filter)
            .with_filter(cli_only),
    )
}
