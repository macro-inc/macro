//! The REST adapter translates Granola meeting-note objects into call resources.
use crate::accounts::{granola, sync};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use granola_sync_core::{
    models::*,
    ports::{Granola, Result},
};
use http::{HeaderMap, Method};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    sync::Arc,
    time::{Duration, SystemTime},
};
use strum::VariantArray;
use {call_core::imports::ImportedCall, call_core::records::*};
use {
    integrations_core::models::ApiHandle, integrations_core::models::ApiRequest,
    integrations_core::service::ApiConnectionsService,
};

/// Granola's REST API through the user's Granola connection.
pub struct GranolaApi<S>(pub Arc<S>);

/// Granola's public API origin.
const GRANOLA_API_URL: &str = "https://public-api.granola.ai/v1";
/// Notes listed per backfill page; small enough that fetching a page's
/// notes and transcripts fits the page's time budget.
const NOTES_PAGE_SIZE: usize = 10;

/// Granola's answer, whatever its status. Never log the body: registration
/// returns the webhook secret.
struct Reply {
    status: u16,
    body: Value,
}

/// Provider IDs are opaque; encode them so one can never change the path.
fn segment(id: &str) -> String {
    url::form_urlencoded::byte_serialize(id.as_bytes()).collect()
}

impl<S: ApiConnectionsService> GranolaApi<S> {
    /// The user's API access to Granola, resolved once per operation.
    async fn handle(&self, connection: &Connection) -> Result<ApiHandle> {
        self.0
            .connection(&connection.user_id, &granola()?, sync()?)
            .await
            .map_err(|_| rootcause::report!(ProviderError::Transport))?
            .ok_or_else(|| rootcause::report!(ProviderError::CredentialChanged).into())
    }

    async fn send(
        &self,
        handle: &ApiHandle,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Reply> {
        let response = self
            .0
            .call(
                handle,
                ApiRequest {
                    method,
                    url: format!("{GRANOLA_API_URL}{path}"),
                    headers: HeaderMap::new(),
                    body,
                },
            )
            .await
            .map_err(|_| rootcause::report!(ProviderError::Transport))?;
        if response.status == http::StatusCode::TOO_MANY_REQUESTS {
            let retry_after = response
                .headers
                .get(http::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(parse_retry_after);
            return Err(rootcause::report!(RateLimited { retry_after }).into());
        }
        // Only successful payloads need to be valid JSON. Preserve other
        // statuses even when a proxy replaces the upstream error envelope.
        let body = if response.body.trim().is_empty() {
            Value::Null
        } else if response.status.is_success() {
            serde_json::from_str(&response.body)
                .map_err(|_| rootcause::report!(ProviderError::Decode))?
        } else {
            serde_json::from_str(&response.body).unwrap_or(Value::Null)
        };
        Ok(Reply {
            status: response.status.as_u16(),
            body,
        })
    }
}

fn checked(response: Reply) -> Result<Value> {
    match response.status {
        200..=299 => Ok(response.body),
        status => Err(rootcause::report!(ProviderError::Http(status)).into()),
    }
}

fn note_missing(response: &Reply) -> bool {
    response.status == 404
        && matches!(
            response.body["code"].as_str(),
            Some("NOT_FOUND" | "NOTE_NOT_FOUND")
        )
}

/// Granola reports scope and cursor validation in a structured error envelope.
fn validation_field(body: &Value, field: &str) -> bool {
    body["code"] == "VALIDATION_ERROR"
        && body["details"]
            .as_array()
            .is_some_and(|details| details.iter().any(|detail| detail["field"] == field))
}

fn parse_retry_after(value: &str) -> Option<Duration> {
    let value = value.trim();
    value
        .parse::<u64>()
        .ok()
        .map(Duration::from_secs)
        .or_else(|| {
            let date = httpdate::parse_http_date(value).ok()?;
            Some(date.duration_since(SystemTime::now()).unwrap_or_default())
        })
}

fn decode<T: DeserializeOwned>(body: Value) -> Result<T> {
    serde_json::from_value(body).map_err(|_| rootcause::report!(ProviderError::Decode).into())
}

fn valid_note_id(id: &str) -> bool {
    id.split_at_checked(4).is_some_and(|(prefix, suffix)| {
        prefix.eq_ignore_ascii_case("not_")
            && suffix.len() == 14
            && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
    })
}

fn decode_note_id<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<NoteId, D::Error> {
    let id = String::deserialize(deserializer)?;
    if !id.starts_with("not_") || !valid_note_id(&id) {
        return Err(serde::de::Error::custom("invalid Granola note ID"));
    }
    Ok(NoteId(id))
}

fn decode_web_url<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    let value = String::deserialize(deserializer)?;
    url::Url::parse(&value).map_err(|_| serde::de::Error::custom("invalid Granola web URL"))?;
    Ok(value)
}

#[async_trait]
impl<S: ApiConnectionsService> Granola for GranolaApi<S> {
    async fn register(
        &self,
        connection: &Connection,
        url: &str,
        scope: Scope,
    ) -> Result<Registration> {
        let handle = self.handle(connection).await?;
        let response = self
            .send(
                &handle,
                Method::POST,
                "/webhook-endpoints",
                Some(json!({
                    "url": url, "scopes": scope.scopes(),
                    "events": EventType::VARIANTS
                })),
            )
            .await?;
        if response.status == 400 && validation_field(&response.body, "scopes") {
            return Ok(Registration::ScopeRejected);
        }
        let body = checked(response)?;
        #[derive(Deserialize)]
        struct Created {
            id: String,
            signing_secret: String,
        }
        let result: Created = decode(body)?;
        Ok(Registration::Registered(Webhook {
            id: result.id,
            secret: SigningSecret(result.signing_secret),
        }))
    }
    async fn unregister(&self, connection: &Connection) -> Result<()> {
        if let Some(id) = &connection.endpoint_id {
            let id = segment(id);
            let handle = self.handle(connection).await?;
            let response = self
                .send(
                    &handle,
                    Method::DELETE,
                    &format!("/webhook-endpoints/{id}"),
                    None,
                )
                .await?;
            if response.status != 404 {
                checked(response)?;
            }
        }
        Ok(())
    }
    async fn meeting(&self, connection: &Connection, id: &NoteId) -> Result<Option<ImportedCall>> {
        if !valid_note_id(id.as_ref()) {
            return Err(rootcause::report!(ProviderError::InvalidNoteId).into());
        }
        let handle = self.handle(connection).await?;
        let response = self
            .send(
                &handle,
                Method::GET,
                &format!("/notes/{}", id.as_ref()),
                None,
            )
            .await?;
        if note_missing(&response) {
            return Ok(None);
        }
        let note: Note = decode(checked(response)?)?;
        if !note.id.as_ref().eq_ignore_ascii_case(id.as_ref()) {
            return Err(rootcause::report!(ProviderError::Decode).into());
        }
        if note.deleted_at.is_some() {
            return Ok(None);
        }
        let mut transcript = Vec::new();
        let mut cursor: Option<String> = None;
        let mut seen = HashSet::new();
        loop {
            let mut path = format!("/notes/{}/transcript", note.id.as_ref());
            if let Some(cursor) = &cursor {
                let query = url::form_urlencoded::Serializer::new(String::new())
                    .append_pair("cursor", cursor)
                    .finish();
                path.push('?');
                path.push_str(&query);
            }
            let response = self.send(&handle, Method::GET, &path, None).await?;
            // Only a documented missing or forbidden first page permits
            // a summary-only import. Later failures would lose transcript data.
            if cursor.is_none()
                && (note_missing(&response)
                    || (response.status == 403 && response.body["code"] == "FORBIDDEN"))
            {
                break;
            }
            let page: TranscriptPage = decode(checked(response)?)?;
            transcript.extend(page.transcript);
            if transcript.len() > 100_000 {
                return Err(rootcause::report!(ProviderError::Decode).into());
            }
            let next = match (page.has_more, page.cursor) {
                (false, None) => break,
                (true, Some(next)) if !next.is_empty() => next,
                _ => return Err(rootcause::report!(ProviderError::Decode).into()),
            };
            if !seen.insert(next.clone()) {
                return Err(rootcause::report!(ProviderError::Decode).into());
            }
            cursor = Some(next);
            // Stay below Granola's five requests/second sustained allowance.
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        // A reconnect can replace the credential while the note or transcript
        // is in flight. Check the same vendor credential before admitting it.
        if !handle.uses_same_credential(&self.handle(connection).await?) {
            return Err(rootcause::report!(ProviderError::CredentialChanged).into());
        }
        Ok(Some(map_meeting(connection, note, transcript)?))
    }
    async fn notes(&self, connection: &Connection, cursor: Option<&str>) -> Result<NotesPage> {
        let handle = self.handle(connection).await?;
        let path = {
            let mut query = url::form_urlencoded::Serializer::new(String::new());
            query.append_pair("page_size", &NOTES_PAGE_SIZE.to_string());
            if let Some(cursor) = cursor {
                query.append_pair("cursor", cursor);
            }
            format!("/notes?{}", query.finish())
        };
        let response = self.send(&handle, Method::GET, &path, None).await?;
        if cursor.is_some() && response.status == 400 && validation_field(&response.body, "cursor")
        {
            return Err(rootcause::report!(ProviderError::InvalidCursor).into());
        }
        let page: ListPage = decode(checked(response)?)?;
        if page.notes.len() > NOTES_PAGE_SIZE {
            return Err(rootcause::report!(ProviderError::Decode).into());
        }
        let next = if page.has_more {
            let cursor = page
                .cursor
                .filter(|c| !c.is_empty())
                .ok_or_else(|| rootcause::report!(ProviderError::Decode))?;
            Some(cursor)
        } else {
            None
        };
        Ok(NotesPage {
            notes: page
                .notes
                .into_iter()
                .map(|note| ListedNote {
                    id: note.id,
                    deleted: note.deleted_at.is_some(),
                })
                .collect(),
            next,
        })
    }
}

#[derive(Deserialize)]
struct Person {
    #[serde(deserialize_with = "Deserialize::deserialize")]
    name: Option<String>,
    email: String,
}

#[derive(Deserialize)]
struct Note {
    #[serde(deserialize_with = "decode_note_id")]
    id: NoteId,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    title: Option<String>,
    owner: Person,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    deleted_at: Option<DateTime<Utc>>,
    #[serde(deserialize_with = "decode_web_url")]
    web_url: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    calendar_event: Option<CalendarEvent>,
    attendees: Vec<Person>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    summary_markdown: Option<String>,
    summary_text: String,
}

#[derive(Deserialize, Serialize)]
struct CalendarEvent {
    #[serde(deserialize_with = "Deserialize::deserialize")]
    event_title: Option<String>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    organiser: Option<String>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    calendar_event_id: Option<String>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    scheduled_start_time: Option<DateTime<Utc>>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    scheduled_end_time: Option<DateTime<Utc>>,
    invitees: Vec<CalendarInvitee>,
}

#[derive(Deserialize, Serialize)]
struct CalendarInvitee {
    email: String,
}

/// A page of `GET /notes`; list items are summaries without content.
#[derive(Deserialize)]
struct ListPage {
    notes: Vec<ListedSummary>,
    #[serde(rename = "hasMore")]
    has_more: bool,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    cursor: Option<String>,
}

#[derive(Deserialize)]
struct ListedSummary {
    #[serde(deserialize_with = "decode_note_id")]
    id: NoteId,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    deleted_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
struct TranscriptPage {
    transcript: Vec<Segment>,
    #[serde(rename = "hasMore")]
    has_more: bool,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    cursor: Option<String>,
}

#[derive(Deserialize)]
struct Segment {
    text: String,
    start_time: DateTime<Utc>,
    end_time: DateTime<Utc>,
    speaker: Speaker,
}

#[derive(Deserialize)]
struct Speaker {
    #[serde(default, deserialize_with = "non_null_optional")]
    name: Option<String>,
    #[serde(default, deserialize_with = "non_null_optional")]
    attribution: Option<Attribution>,
    #[serde(default, deserialize_with = "non_null_optional")]
    diarization_label: Option<String>,
    source: SpeakerSource,
}

fn non_null_optional<'de, D, T>(deserializer: D) -> std::result::Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Attribution {
    Me,
    Them,
}

#[derive(Deserialize, strum::AsRefStr)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
enum SpeakerSource {
    Microphone,
    Speaker,
}

fn map_meeting(
    connection: &Connection,
    note: Note,
    segments: Vec<Segment>,
) -> Result<ImportedCall> {
    let start = segments.iter().map(|s| s.start_time).min();
    // Transcript timing is what was observed; without it, the meeting starts
    // when its calendar event was scheduled, else when its note was created,
    // so an old meeting never sorts as one held when it was imported.
    let scheduled = note
        .calendar_event
        .as_ref()
        .and_then(|event| event.scheduled_start_time);
    let started_at = start.or(scheduled).or(Some(note.created_at));
    let end = segments.iter().map(|s| s.end_time).max();
    let mut emails = HashSet::new();
    let participants = note
        .attendees
        .into_iter()
        .filter(|p| emails.insert(p.email.to_lowercase()))
        .map(|p| CallParticipant {
            id: macro_uuid::generate_uuid_v7(),
            user_id: None,
            display_name: p.name,
            email: Some(p.email),
            phone: None,
            external_id: None,
            attendance: vec![],
        })
        .collect();
    let segments = segments
        .into_iter()
        .enumerate()
        .map(|(index, segment)| {
            let s = segment.speaker;
            let speaker_label = s
                .name
                .or(s.diarization_label)
                .or_else(|| match s.attribution {
                    Some(Attribution::Me) => Some(
                        note.owner
                            .name
                            .clone()
                            .unwrap_or_else(|| note.owner.email.clone()),
                    ),
                    Some(Attribution::Them) => Some("Other participants".into()),
                    None => Some(s.source.as_ref().to_owned()),
                });
            let start_ms = start.map(|origin| (segment.start_time - origin).num_milliseconds());
            let end_ms = start.map(|origin| (segment.end_time - origin).num_milliseconds());
            // Retain text if the provider supplies malformed timing.
            let valid = start_ms.is_none_or(|v| v >= 0)
                && end_ms.is_none_or(|v| v >= 0)
                && !matches!((start_ms, end_ms), (Some(a), Some(b)) if b < a);
            CallTranscriptSegment {
                sequence_num: index as i32,
                participant_id: None,
                speaker_label,
                content: segment.text,
                start_ms: if valid { start_ms } else { None },
                end_ms: if valid { end_ms } else { None },
            }
        })
        .collect::<Vec<_>>();
    let transcript = (!segments.is_empty()).then(|| CallTranscript {
        id: macro_uuid::generate_uuid_v7(),
        recording_id: None,
        language: None,
        provider: Some(CallProvider::Granola),
        started_at: start,
        segments,
    });
    let mut metadata = serde_json::Map::new();
    metadata.insert(
        "summary".into(),
        json!(note.summary_markdown.unwrap_or(note.summary_text)),
    );
    metadata.insert("calendarEvent".into(), json!(note.calendar_event));
    metadata.insert("sourceTitle".into(), json!(note.title));
    // Private scratch notes are intentionally not part of a meeting import.
    Ok(ImportedCall {
        title: note.title,
        started_at,
        ended_at: end.filter(|end| started_at.is_none_or(|start| *end >= start)),
        participants,
        transcript,
        source: CallSource {
            user_id: connection.user_id.clone(),
            namespace: connection.namespace.to_string(),
            provider: CallProvider::Granola,
            object_type: "note".into(),
            external_id: ExternalCallId(note.id.0),
            external_url: Some(note.web_url),
            external_updated_at: Some(note.updated_at),
            synced_at: Some(Utc::now()),
            metadata,
        },
    })
}

#[cfg(test)]
mod test;
