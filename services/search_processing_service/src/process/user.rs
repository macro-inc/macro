use opensearch_client::OpensearchClient;

#[cfg(test)]
mod test;

#[tracing::instrument(skip(opensearch_client, user_profile_id), err)]
pub async fn remove_user_profile(
    opensearch_client: &OpensearchClient,
    user_profile_id: &str,
    calendar_search_enabled: bool,
) -> anyhow::Result<()> {
    if !user_profile_id.starts_with("macro|") {
        anyhow::bail!("user id must start with `macro|`");
    }

    // Delete documents of user
    opensearch_client
        .delete_documents_by_owner_id(user_profile_id)
        .await?;

    // Delete chats of user
    opensearch_client
        .delete_chat_by_user_id(user_profile_id)
        .await?;

    // Delete emails of user
    opensearch_client
        .delete_email_messages_by_user_id(user_profile_id)
        .await?;

    if calendar_search_enabled {
        opensearch_client
            .delete_calendar_events_by_owner_id(user_profile_id)
            .await?;
    }

    Ok(())
}
