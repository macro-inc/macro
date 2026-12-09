use std::path::Path;

use agent_loop::structured_output::{DynamicSchema, dynamic_structured_completion};
use agent_loop::{Message, PredefinedModel};
use anyhow::{Context as _, Result};
use lexical_client::LexicalClient;
use serde_json::json;
use sqlx::PgPool;
use task_dedup_core::eval::{CorpusTask, EvalCorpus};

use crate::core::{BodySource, CandidateRow, SensitivityScreen};

impl BodySource for LexicalClient {
    async fn task_body(&self, id: &str) -> Result<String> {
        self.get_embedding_markdown(id)
            .await
            .map(|markdown| markdown.into_string())
    }
}

pub(super) struct HaikuScreen;

impl SensitivityScreen for HaikuScreen {
    async fn is_sensitive(&self, title: &str, body: &str) -> bool {
        is_sensitive(&NoopRecorder, title, body).await
    }
}

static SENSITIVITY_PROMPT: &str = r#"You screen internal engineering task descriptions before they are committed to a shared test fixture.

Answer whether the task contains SENSITIVE content that should not be committed. Sensitive means any of:
- HR or personnel decisions (hiring, firing, performance, promotions, complaints)
- compensation, salary, equity, or offer details
- payment details, financial account numbers, invoices, or revenue figures tied to a named customer
- SSNs, government ids, passport/license numbers
- secrets, API keys, passwords, private keys, credentials
- personal or medical information about an identifiable individual
- legal/contractual matters marked confidential

Ordinary engineering work (bugs, features, refactors, infra, UI, product ideas) is NOT sensitive, even if it names a product, service, or teammate. When genuinely unsure, mark it sensitive."#;

/// No-op usage recorder: the puller must not write ai_usage rows into the source
/// database, so the Haiku sensitivity calls are recorded nowhere.
struct NoopRecorder;

impl ai_usage_core::UsageRecorder for NoopRecorder {
    fn record(&self, _event: ai_usage_core::UsageEvent) {}
}

/// Asks Haiku whether a task is sensitive. Fails closed: any model or parse
/// error is treated as sensitive so questionable rows are excluded.
async fn is_sensitive(
    recorder: &dyn ai_usage_core::UsageRecorder,
    title: &str,
    body: &str,
) -> bool {
    let body_for_prompt = if body.is_empty() { "<empty>" } else { body };
    let prompt = format!("Task title:\n{title}\n\nTask body:\n{body_for_prompt}");
    let schema = DynamicSchema {
        name: "SensitivityScreen".to_string(),
        description: Some("Whether a task contains sensitive content.".to_string()),
        schema: json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["sensitive"],
            "properties": {
                "sensitive": { "type": "boolean" },
                "reason": { "type": "string" }
            }
        }),
    };

    let value = dynamic_structured_completion(
        PredefinedModel::Fast,
        SENSITIVITY_PROMPT,
        vec![Message::user(prompt)],
        schema,
        recorder,
        ai_usage_core::UsageContext::system(ai_usage_core::AiFeature::Automation),
    )
    .await;

    match value {
        Ok(value) => value
            .get("sensitive")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(true),
        Err(_) => true,
    }
}

/// Fetches the given document ids (whatever their sub-type), with owner + raw
/// property values, for `--id` mode. Missing/deleted ids are simply absent from
/// the result.
pub(super) async fn fetch_by_ids(pool: &PgPool, ids: &[String]) -> Result<Vec<CandidateRow>> {
    let rows = sqlx::query!(
        r#"
        SELECT
            d.id AS "id!",
            d.name AS "title!",
            d.owner AS "owner!",
            COALESCE(
                (
                    SELECT json_agg(
                        json_build_object(
                            'property', pd.display_name,
                            'data_type', pd.data_type,
                            'values', ep.values
                        )
                    )
                    FROM entity_properties ep
                    JOIN property_definitions pd ON pd.id = ep.property_definition_id
                    WHERE ep.entity_id = d.id
                      AND ep.entity_type = 'TASK'::property_entity_type
                      AND ep.values IS NOT NULL
                ),
                '[]'::json
            ) AS "properties!"
        FROM "Document" d
        WHERE d.id = ANY($1)
          AND d."deletedAt" IS NULL
        "#,
        ids,
    )
    .fetch_all(pool)
    .await
    .context("failed to query tasks by id")?;

    Ok(rows
        .into_iter()
        .map(|row| CandidateRow {
            id: row.id,
            title: row.title,
            owner: row.owner,
            properties: row.properties,
        })
        .collect())
}

/// Selects the most recent employee-created tasks with owner + raw property
/// values. Bodies are fetched separately from the lexical service.
pub(super) async fn fetch_candidates(
    pool: &PgPool,
    max_candidates: i64,
    min_title_chars: i32,
) -> Result<Vec<CandidateRow>> {
    let rows = sqlx::query!(
        r#"
        SELECT
            d.id AS "id!",
            d.name AS "title!",
            d.owner AS "owner!",
            COALESCE(
                (
                    SELECT json_agg(
                        json_build_object(
                            'property', pd.display_name,
                            'data_type', pd.data_type,
                            'values', ep.values
                        )
                    )
                    FROM entity_properties ep
                    JOIN property_definitions pd ON pd.id = ep.property_definition_id
                    WHERE ep.entity_id = d.id
                      AND ep.entity_type = 'TASK'::property_entity_type
                      AND ep.values IS NOT NULL
                ),
                '[]'::json
            ) AS "properties!"
        FROM document_sub_type dst
        JOIN "Document" d ON d.id = dst.document_id
        WHERE dst.sub_type = 'task'
          AND d."deletedAt" IS NULL
          AND d.owner LIKE 'macro|%@macro.com'
          AND length(btrim(d.name)) >= $1
        ORDER BY d."createdAt" DESC
        LIMIT $2
        "#,
        min_title_chars,
        max_candidates,
    )
    .fetch_all(pool)
    .await
    .context("failed to query tasks")?;

    Ok(rows
        .into_iter()
        .map(|row| CandidateRow {
            id: row.id,
            title: row.title,
            owner: row.owner,
            properties: row.properties,
        })
        .collect())
}

pub(super) fn write_corpus(path: &Path, tasks: Vec<CorpusTask>) -> Result<usize> {
    let corpus = EvalCorpus {
        tasks,
        pairs: Vec::new(),
    };
    let json = corpus.to_json()?;
    std::fs::write(path, json).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(corpus.tasks.len())
}
