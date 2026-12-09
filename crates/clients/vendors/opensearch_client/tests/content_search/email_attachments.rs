//! Document search filters on `is_email_attachment` on the parent document:
//! `Some(true)` keeps only attachments, `Some(false)` leaves them out with a
//! `must_not` on `true` so a parent indexed without the field still matches as
//! a plain file, and `None` returns every matching document.

use std::collections::BTreeSet;

use anyhow::bail;
use opensearch::{IndexParts, OpenSearch};
use opensearch_client::{
    OpensearchClient,
    date_format::EpochMillis,
    search::{
        documents::{DocumentSearchMode, DocumentTermMatching},
        unified::{UnifiedDocumentSearchArgs, UnifiedSearchArgs},
    },
    upsert::document::UpsertDocumentArgs,
};
use opensearch_types::OpenSearchEntityType;
use search_cursor_types::SearchCursorOption;
use uuid::Uuid;

use crate::{SEARCH_INDICES, UPDATED_AT_MILLIS, VIEWER, count_documents, refresh, test_clients};

const PLAIN: u128 = 1;
const ATTACHMENT: u128 = 2;
const WITHOUT_FIELD: u128 = 3;
const ALL_DOCS: [u128; 3] = [PLAIN, ATTACHMENT, WITHOUT_FIELD];

fn document(n: u128) -> Uuid {
    Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_a100 + n)
}

#[tokio::test]
async fn document_search_filters_on_email_attachment_status() -> anyhow::Result<()> {
    let _one_at_a_time = SEARCH_INDICES.lock().await;
    let (client, raw, url) = test_clients()?;

    let ids: Vec<String> = ALL_DOCS.iter().map(|n| document(*n).to_string()).collect();
    let others = count_documents(
        &raw,
        "documents",
        serde_json::json!({ "bool": { "must_not": [{ "terms": { "entity_id": ids } }] } }),
    )
    .await?;
    if others != 0 {
        bail!("`documents` at {url} holds {others} documents this test did not write");
    }

    let result = seed_and_search(&client, &raw).await;
    let removed = remove(&client, &raw).await;
    let failures = match (result, removed) {
        (Err(error), Err(cleanup)) => {
            bail!("{error:#}; removing what it seeded also failed: {cleanup:#}")
        }
        (result, removed) => {
            removed?;
            result?
        }
    };
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

async fn seed_and_search(
    client: &OpensearchClient,
    raw: &OpenSearch,
) -> anyhow::Result<Vec<String>> {
    let updated_at = EpochMillis::new(UPDATED_AT_MILLIS)?;
    let text = "quarterly attachment forecast summary";
    let chunks: Vec<UpsertDocumentArgs> = ALL_DOCS
        .iter()
        .map(|n| UpsertDocumentArgs {
            document_id: document(*n).to_string(),
            node_id: format!("node-{n}"),
            document_name: format!("{text} {n}"),
            file_type: "md".to_string(),
            owner_id: VIEWER.to_string(),
            raw_content: None,
            content: text.to_string(),
            updated_at_millis: updated_at,
            sub_type: None,
            properties: Vec::new(),
            is_email_attachment: *n == ATTACHMENT,
        })
        .collect();
    client.bulk_upsert_documents(&chunks, None).await?;

    // Overwrite one parent without `is_email_attachment` to match a parent
    // indexed before the field existed; its child chunk stays on the shard.
    let without_field_id = document(WITHOUT_FIELD).to_string();
    raw.index(IndexParts::IndexId("documents", &without_field_id))
        .routing(&without_field_id)
        .body(serde_json::json!({
            "entity_id": &without_field_id,
            "document_name": format!("{text} {WITHOUT_FIELD}"),
            "owner_id": VIEWER,
            "file_type": "md",
            "updated_at_millis": UPDATED_AT_MILLIS,
            "document_relation": "document",
        }))
        .send()
        .await?
        .error_for_status_code()?;
    refresh(raw, "documents").await?;

    let terms: Vec<String> = text.split_whitespace().map(str::to_string).collect();
    let cases: &[(Option<bool>, &[u128])] = &[
        (Some(true), &[ATTACHMENT]),
        (Some(false), &[PLAIN, WITHOUT_FIELD]),
        (None, &[PLAIN, ATTACHMENT, WITHOUT_FIELD]),
    ];

    let mut failures = Vec::new();
    for mode in [
        DocumentSearchMode::Content,
        DocumentSearchMode::Name,
        DocumentSearchMode::NameContent,
    ] {
        for term_matching in [DocumentTermMatching::All, DocumentTermMatching::Dynamic] {
            for (filter, expected_docs) in cases {
                let (hits, _) = client
                    .search_unified(UnifiedSearchArgs {
                        user_id: VIEWER.to_string(),
                        page_size: 50,
                        match_type: "partial".to_string(),
                        cursor: SearchCursorOption::default(),
                        search_indices: [OpenSearchEntityType::Documents].into(),
                        document_search_args: UnifiedDocumentSearchArgs {
                            terms: terms.clone(),
                            is_email_attachment: *filter,
                            mode,
                            term_matching,
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .await?;
                let found: BTreeSet<Uuid> = hits.iter().map(|hit| hit.entity_id).collect();
                let expected: BTreeSet<Uuid> = expected_docs.iter().map(|n| document(*n)).collect();
                if found != expected {
                    failures.push(format!(
                        "filter={filter:?} mode={mode:?} matching={term_matching:?}: expected {expected:?}, found {found:?}"
                    ));
                }
            }
        }
    }
    Ok(failures)
}

async fn remove(client: &OpensearchClient, raw: &OpenSearch) -> anyhow::Result<()> {
    refresh(raw, "documents").await?;
    for n in ALL_DOCS {
        client
            .delete_document(&document(n).to_string(), None)
            .await?;
    }
    refresh(raw, "documents").await?;
    Ok(())
}
