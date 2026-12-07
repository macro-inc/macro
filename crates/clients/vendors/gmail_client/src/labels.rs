use crate::error::{decode_json_response, unsuccessful_response};
use crate::{GmailApiHttpError, GmailClient};
use email_types::gmail::labels::{GmailLabel, GmailLabelsResponse};
use email_types::gmail::{BatchModifyLabelsRequest, ModifyLabelsRequest};

/// Modifies the labels for a specific message in Gmail.
#[tracing::instrument(
    skip(client, access_token),
    fields(provider_message_id = %provider_message_id),
    err
)]
pub async fn modify_message_labels(
    client: &GmailClient,
    access_token: &str,
    provider_message_id: &str,
    label_ids_to_add: &[String],
    label_ids_to_remove: &[String],
) -> Result<(), GmailApiHttpError> {
    let url = format!(
        "{}/users/me/messages/{}/modify",
        client.base_url, provider_message_id
    );
    let payload = ModifyLabelsRequest {
        add_label_ids: label_ids_to_add.to_vec(),
        remove_label_ids: label_ids_to_remove.to_vec(),
    };
    let response = client
        .inner
        .post(url)
        .bearer_auth(access_token)
        .json(&payload)
        .send()
        .await
        .map_err(GmailApiHttpError::transport)?;

    if !response.status().is_success() {
        return Err(unsuccessful_response(response).await);
    }

    Ok(())
}

/// Modifies the labels of many messages in one request. Gmail ignores ids
/// that don't name a message in the mailbox instead of failing the request.
#[tracing::instrument(
    skip(client, access_token, provider_message_ids),
    fields(message_count = provider_message_ids.len()),
    err
)]
pub async fn batch_modify_message_labels(
    client: &GmailClient,
    access_token: &str,
    provider_message_ids: &[String],
    label_ids_to_add: &[String],
    label_ids_to_remove: &[String],
) -> Result<(), GmailApiHttpError> {
    let payload = BatchModifyLabelsRequest {
        ids: provider_message_ids.to_vec(),
        add_label_ids: label_ids_to_add.to_vec(),
        remove_label_ids: label_ids_to_remove.to_vec(),
    };
    let response = client
        .inner
        .post(format!("{}/users/me/messages/batchModify", client.base_url))
        .bearer_auth(access_token)
        .json(&payload)
        .send()
        .await
        .map_err(GmailApiHttpError::transport)?;

    if !response.status().is_success() {
        return Err(unsuccessful_response(response).await);
    }

    Ok(())
}

/// Fetches the user's raw Gmail labels.
#[tracing::instrument(skip(client, access_token), err)]
pub async fn fetch_user_labels(
    client: &GmailClient,
    access_token: &str,
) -> Result<Vec<GmailLabel>, GmailApiHttpError> {
    let response = client
        .inner
        .get(format!("{}/users/me/labels", client.base_url))
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(GmailApiHttpError::transport)?;

    if !response.status().is_success() {
        return Err(unsuccessful_response(response).await);
    }

    let response = decode_json_response::<GmailLabelsResponse>(response).await?;
    Ok(response.labels)
}

/// Creates a Gmail label from the supplied wire request.
#[tracing::instrument(skip(client, access_token), err)]
pub async fn create_label(
    client: &GmailClient,
    access_token: &str,
    request: &GmailLabel,
) -> Result<GmailLabel, GmailApiHttpError> {
    let response = client
        .inner
        .post(format!("{}/users/me/labels", client.base_url))
        .bearer_auth(access_token)
        .json(request)
        .send()
        .await
        .map_err(GmailApiHttpError::transport)?;

    if !response.status().is_success() {
        return Err(unsuccessful_response(response).await);
    }

    decode_json_response(response).await
}

/// Deletes a Gmail label by provider ID.
#[tracing::instrument(skip(client, access_token), fields(label_id = %label_id), err)]
pub async fn delete_gmail_label(
    client: &GmailClient,
    access_token: &str,
    label_id: &str,
) -> Result<(), GmailApiHttpError> {
    let response = client
        .inner
        .delete(format!("{}/users/me/labels/{label_id}", client.base_url))
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(GmailApiHttpError::transport)?;

    if !response.status().is_success() {
        return Err(unsuccessful_response(response).await);
    }

    Ok(())
}

/// Renames a Gmail label without changing its color or visibility.
#[tracing::instrument(skip_all, err)]
pub async fn rename_label(
    client: &GmailClient,
    access_token: &str,
    label_id: &str,
    name: &str,
) -> Result<(), GmailApiHttpError> {
    let mut url = reqwest::Url::parse(&format!("{}/users/me/labels/", client.base_url))
        .map_err(|_| GmailApiHttpError::InvalidResponse("Invalid Gmail base URL".into()))?;
    url.path_segments_mut()
        .map_err(|_| GmailApiHttpError::InvalidResponse("Invalid Gmail URL path".into()))?
        .pop_if_empty()
        .push(label_id);
    let response = client
        .inner
        .patch(url)
        .bearer_auth(access_token)
        .json(&serde_json::json!({ "name": name }))
        .send()
        .await
        .map_err(GmailApiHttpError::transport)?;
    if !response.status().is_success() {
        return Err(unsuccessful_response(response).await);
    }
    Ok(())
}

#[cfg(test)]
mod test;
