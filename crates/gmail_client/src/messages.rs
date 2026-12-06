use std::cmp::min;

use base64::Engine;
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use models_email::gmail::{
    DELIVERY_ID_HEADER, Header, ListMessagesResponse, MessageResource, MinimalMessageResource,
    SendMessagePayload, SentMessageResource,
};

use crate::error::{decode_json_response, unsuccessful_response};
use crate::{GmailApiHttpError, GmailClient};

#[cfg(test)]
mod test;

// 500 is the max allowed by the gmail api
pub const LIST_MESSAGES_BATCH_SIZE: u32 = 500;

/// Lists message provider ids up to the requested number (capped at 500 by the
/// Gmail API), most recent first. `label_ids` restricts the result to messages
/// carrying all of the given Gmail label ids; an empty slice applies no filter.
#[tracing::instrument(skip(client, access_token), err)]
pub(crate) async fn list_messages(
    client: &GmailClient,
    access_token: &str,
    num_messages: u32,
    label_ids: &[&str],
) -> Result<Vec<String>, GmailApiHttpError> {
    if num_messages == 0 {
        return Ok(Vec::new());
    }

    let batch_size = min(num_messages, LIST_MESSAGES_BATCH_SIZE);
    let url = format!("{}/users/me/messages", client.base_url);
    let mut query_params = vec![("maxResults", batch_size.to_string())];

    for label_id in label_ids {
        query_params.push(("labelIds", label_id.to_string()));
    }

    let response = client
        .inner
        .get(url)
        .bearer_auth(access_token)
        .query(&query_params)
        .send()
        .await
        .map_err(GmailApiHttpError::transport)?;

    if !response.status().is_success() {
        return Err(unsuccessful_response(response).await);
    }

    let gmail_response: ListMessagesResponse = decode_json_response(response).await?;
    Ok(gmail_response
        .messages
        .unwrap_or_default()
        .into_iter()
        .map(|message| message.id)
        .collect())
}

/// Lists one page of up to `max_results` (capped at 500) provider ids of
/// messages received at or after `since_seconds` (Unix time), newest first,
/// carrying all of `label_ids`; `page_token` continues a previous page.
/// Gmail may answer a page short of `maxResults` with more to come.
#[tracing::instrument(skip(client, access_token, page_token), err)]
pub(crate) async fn list_messages_since(
    client: &GmailClient,
    access_token: &str,
    max_results: u32,
    label_ids: &[&str],
    since_seconds: i64,
    page_token: Option<&str>,
) -> Result<ListMessagesResponse, GmailApiHttpError> {
    // Gmail's `after:` takes seconds as well as dates, and compares the time Gmail received the message.
    let mut query_params = vec![
        (
            "maxResults",
            min(max_results, LIST_MESSAGES_BATCH_SIZE).to_string(),
        ),
        ("q", format!("after:{}", since_seconds.saturating_sub(1))),
    ];
    for label_id in label_ids {
        query_params.push(("labelIds", label_id.to_string()));
    }
    if let Some(token) = page_token {
        query_params.push(("pageToken", token.to_string()));
    }
    let response = client
        .inner
        .get(format!("{}/users/me/messages", client.base_url))
        .bearer_auth(access_token)
        .query(&query_params)
        .send()
        .await
        .map_err(GmailApiHttpError::transport)?;
    if !response.status().is_success() {
        return Err(unsuccessful_response(response).await);
    }
    decode_json_response(response).await
}

/// Finds a unique sent message, including messages moved into spam or trash.
/// Ambiguous or incomplete search responses must never count as proof of absence.
/// Gmail replaces the Message-ID of a message it sends, so when `sent_after`
/// (Unix seconds) is known, mail sent within minutes of then is also matched
/// by the delivery identifier header Gmail keeps.
#[tracing::instrument(skip(client, access_token, message_id), err)]
pub(crate) async fn find_sent_message(
    client: &GmailClient,
    access_token: &str,
    message_id: &str,
    sent_after: Option<i64>,
) -> Result<Option<SentMessageResource>, GmailApiHttpError> {
    if let Some(found) = find_sent_by_message_id(client, access_token, message_id).await? {
        return Ok(Some(found));
    }
    let Some(sent_after) = sent_after else {
        return Ok(None);
    };
    find_sent_by_delivery_header(client, access_token, message_id, sent_after).await
}

async fn find_sent_by_delivery_header(
    client: &GmailClient,
    access_token: &str,
    message_id: &str,
    sent_after: i64,
) -> Result<Option<SentMessageResource>, GmailApiHttpError> {
    let mut found_last: Option<SentMessageResource> = None;
    let mut page_token: Option<String> = None;
    loop {
        // The send is dispatched right after `sent_after` and times out within
        // a minute, so a fixed window with slack for clock skew holds the copy
        // and keeps the scan small however long reconciliation retries.
        let mut query_params = vec![
            (
                "q",
                format!(
                    "after:{} before:{}",
                    sent_after.saturating_sub(60),
                    sent_after.saturating_add(600)
                ),
            ),
            ("labelIds", "SENT".to_string()),
            ("includeSpamTrash", "true".to_string()),
            ("maxResults", LIST_MESSAGES_BATCH_SIZE.to_string()),
        ];
        if let Some(token) = &page_token {
            query_params.push(("pageToken", token.clone()));
        }
        let response = client
            .inner
            .get(format!("{}/users/me/messages", client.base_url))
            .bearer_auth(access_token)
            .query(&query_params)
            .send()
            .await
            .map_err(GmailApiHttpError::transport)?;
        if !response.status().is_success() {
            return Err(unsuccessful_response(response).await);
        }
        let page: SentMessageMatches = decode_json_response(response).await?;
        for candidate in page.messages.unwrap_or_default() {
            let response = client
                .inner
                .get(format!(
                    "{}/users/me/messages/{}",
                    client.base_url, candidate.id
                ))
                .bearer_auth(access_token)
                .query(&[
                    ("format", "metadata"),
                    ("metadataHeaders", DELIVERY_ID_HEADER),
                ])
                .send()
                .await
                .map_err(GmailApiHttpError::transport)?;
            if response.status() == reqwest::StatusCode::NOT_FOUND {
                continue;
            }
            if !response.status().is_success() {
                return Err(unsuccessful_response(response).await);
            }
            let metadata: SentMessageMetadata = decode_json_response(response).await?;
            let matches = metadata.payload.headers.iter().any(|header| {
                header.name.eq_ignore_ascii_case(DELIVERY_ID_HEADER)
                    && header.value.trim().trim_matches(['<', '>']) == message_id
            });
            if !matches || metadata.id.is_empty() || metadata.thread_id.is_empty() {
                continue;
            }
            // Results are newest first, so the last match is the original send;
            // a later copy (e.g. a resend that kept the header) is not it.
            found_last = Some(SentMessageResource {
                id: metadata.id,
                thread_id: metadata.thread_id,
            });
        }
        match page.next_page_token {
            Some(token) => page_token = Some(token),
            None => return Ok(found_last),
        }
    }
}

async fn find_sent_by_message_id(
    client: &GmailClient,
    access_token: &str,
    message_id: &str,
) -> Result<Option<SentMessageResource>, GmailApiHttpError> {
    let response = client
        .inner
        .get(format!("{}/users/me/messages", client.base_url))
        .bearer_auth(access_token)
        .query(&[
            ("q", format!("rfc822msgid:<{message_id}>")),
            ("labelIds", "SENT".to_string()),
            ("includeSpamTrash", "true".to_string()),
            ("maxResults", "2".to_string()),
        ])
        .send()
        .await
        .map_err(GmailApiHttpError::transport)?;
    if !response.status().is_success() {
        return Err(unsuccessful_response(response).await);
    }
    let matches: SentMessageMatches = decode_json_response(response).await?;
    let mut messages = matches.messages.unwrap_or_default();
    if messages.len() > 1 || matches.next_page_token.is_some() {
        return Err(GmailApiHttpError::InvalidResponse(
            "multiple sent messages match the delivery identifier".to_string(),
        ));
    }
    if messages
        .iter()
        .any(|message| message.id.is_empty() || message.thread_id.is_empty())
    {
        return Err(GmailApiHttpError::InvalidResponse(
            "sent message match omitted provider identifiers".to_string(),
        ));
    }
    Ok(messages.pop())
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SentMessageMatches {
    messages: Option<Vec<SentMessageResource>>,
    next_page_token: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SentMessageMetadata {
    id: String,
    thread_id: String,
    payload: SentMessageHeaders,
}

#[derive(serde::Deserialize)]
struct SentMessageHeaders {
    #[serde(default)]
    headers: Vec<Header>,
}

#[tracing::instrument(skip(client, access_token), err)]
pub(crate) async fn get_message(
    client: &GmailClient,
    access_token: &str,
    message_provider_id: &str,
) -> Result<Option<MessageResource>, GmailApiHttpError> {
    let url = format!(
        "{}/users/me/messages/{}",
        client.base_url, message_provider_id
    );
    let response = client
        .inner
        .get(url)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(GmailApiHttpError::transport)?;

    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(unsuccessful_response(response).await);
    }

    decode_json_response(response).await.map(Some)
}

/// Gets a message's original RFC 822 bytes using `format=raw`.
#[tracing::instrument(skip(client, access_token), err)]
pub(crate) async fn get_raw_message(
    client: &GmailClient,
    access_token: &str,
    message_provider_id: &str,
) -> Result<Option<Vec<u8>>, GmailApiHttpError> {
    let url = format!(
        "{}/users/me/messages/{}",
        client.base_url, message_provider_id
    );
    let response = client
        .inner
        .get(url)
        .bearer_auth(access_token)
        .query(&[("format", "raw")])
        .send()
        .await
        .map_err(GmailApiHttpError::transport)?;

    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(unsuccessful_response(response).await);
    }

    let message: RawMessageResource = decode_json_response(response).await?;
    URL_SAFE
        .decode(&message.raw)
        .or_else(|_| URL_SAFE_NO_PAD.decode(&message.raw))
        .map(Some)
        .map_err(|error| {
            GmailApiHttpError::InvalidResponse(format!(
                "raw message was not valid base64url: {error}"
            ))
        })
}

#[derive(serde::Deserialize)]
struct RawMessageResource {
    raw: String,
}

// Gets a message without the body using `format=minimal`.
#[tracing::instrument(skip(client, access_token), err)]
pub(crate) async fn get_message_label_ids(
    client: &GmailClient,
    access_token: &str,
    message_provider_id: &str,
) -> Result<Option<Vec<String>>, GmailApiHttpError> {
    let url = format!(
        "{}/users/me/messages/{}",
        client.base_url, message_provider_id
    );
    let response = client
        .inner
        .get(url)
        .bearer_auth(access_token)
        .query(&[("format", "minimal")])
        .send()
        .await
        .map_err(GmailApiHttpError::transport)?;

    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(unsuccessful_response(response).await);
    }

    let message: MinimalMessageResource = decode_json_response(response).await?;
    Ok(Some(message.label_ids))
}

/// Sends prepared MIME bytes through the Gmail API.
#[tracing::instrument(skip(client, access_token, mime), err)]
pub(crate) async fn send_message(
    client: &GmailClient,
    access_token: &str,
    mime: &[u8],
    thread_id: Option<&str>,
) -> Result<SentMessageResource, GmailApiHttpError> {
    let url = format!("{}/users/me/messages/send", client.base_url);
    let payload = SendMessagePayload {
        raw: URL_SAFE_NO_PAD.encode(mime),
        thread_id: thread_id.map(str::to_owned),
    };

    let response = client
        .send_client
        .post(url)
        .bearer_auth(access_token)
        .json(&payload)
        .send()
        .await
        .map_err(GmailApiHttpError::transport)?;

    if !response.status().is_success() {
        return Err(unsuccessful_response(response).await);
    }

    decode_json_response(response).await
}
