use models_opensearch::SearchIndex;

use crate::{
    Result,
    date_format::EpochMillis,
    error::{OpensearchClientError, OpensearchOperation},
    search::channels::link_for_index,
};

/// The arguments for upserting a channel message into the opensearch index.
/// Threadless messages are indexed with `thread_id == message_id`.
#[derive(Debug, serde::Serialize)]
pub struct UpsertChannelMessageArgs {
    #[serde(rename = "entity_id")]
    pub channel_id: String,
    pub channel_type: String,
    pub org_id: Option<i64>,
    pub message_id: String,
    pub thread_id: String,
    pub sender_id: String,
    /// Searchable fallback display name, never an authenticated sender identity.
    pub imported_author: Option<String>,
    pub mentions: Vec<String>,
    pub content: String,
    /// The web links the message shares, as written, each once: searched by
    /// the words of their URLs, which `content` keeps whole or, behind a
    /// label, leaves out.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        serialize_with = "links_for_index"
    )]
    pub links: Vec<String>,
    pub created_at_millis: EpochMillis,
    pub updated_at_millis: EpochMillis,
}

fn links_for_index<S: serde::Serializer>(
    links: &[String],
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    serializer.collect_seq(links.iter().map(|link| link_for_index(link)))
}

#[cfg(test)]
mod test;

#[tracing::instrument(skip_all)]
pub(crate) async fn upsert_channel_message(
    client: &opensearch::OpenSearch,
    args: &UpsertChannelMessageArgs,
    index_override: Option<&str>,
) -> Result<()> {
    let id = format!("{}:{}", args.channel_id, args.message_id);
    let index = index_override.unwrap_or(SearchIndex::Channels.as_ref());

    let response = client
        .index(opensearch::IndexParts::IndexId(index, &id))
        .body(args)
        .send()
        .await
        .map_err(|err| {
            OpensearchClientError::request_failed(OpensearchOperation::UpsertChannelMessage, &err)
        })?;

    let status_code = response.status_code();
    if status_code.is_success() {
        tracing::trace!(id=%id, "channel message upserted successfully");
    } else {
        let body = response.text().await.map_err(|err| {
            OpensearchClientError::deserialization_failed(
                OpensearchOperation::UpsertChannelMessage,
                &err,
            )
        })?;

        tracing::error!(
            status_code=%status_code,
            body=%body,
            "error upserting channel message",
        );

        return Err(OpensearchClientError::Unknown {
            details: body,
            operation: OpensearchOperation::UpsertChannelMessage,
        });
    }
    Ok(())
}
