//! The REST adapter translates Granola meeting-note objects into call resources.
use crate::domain::{
    models::*,
    ports::{Granola, Result},
};
use crate::outbound::accounts::granola;
use async_trait::async_trait;
use call::domain::{imports::ImportedCall, records::*};
use chrono::{DateTime, Utc};
use connectors::{ApiConnectionsService, ApiHandle, ApiRequest};
use http::{HeaderMap, Method};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashSet, sync::Arc};
use strum::VariantArray;

/// Granola's REST API through the user's Granola connection.
pub struct GranolaApi<S>(pub Arc<S>);

/// Granola's public API origin.
const GRANOLA_API_URL: &str = "https://public-api.granola.ai/v1";
/// Notes listed per backfill page; small enough that fetching a page's
/// notes and transcripts fits the page's time budget.
const NOTES_PAGE_SIZE: &str = "10";

/// Granola's answer, whatever its status. Never log the body: registration
/// returns the webhook secret.
struct Reply {
    status: u16,
    body: Value,
    /// `Retry-After` in seconds, when Granola sent one.
    retry_after: Option<std::time::Duration>,
}

/// Provider IDs are opaque; encode them so one can never change the path.
fn segment(id: &str) -> String {
    url::form_urlencoded::byte_serialize(id.as_bytes()).collect()
}

impl<S: ApiConnectionsService> GranolaApi<S> {
    /// The user's API access to Granola, resolved once per operation.
    async fn handle(&self, connection: &Connection) -> Result<ApiHandle> {
        self.0
            .connection(&connection.user_id, &granola()?)
            .await?
            .ok_or_else(|| rootcause::report!("the user's Granola connection gives no API access"))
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
            .await?;
        // Preserve status for provider-specific retries and missing resources.
        let body = if response.body.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&response.body)
                .map_err(|error| rootcause::report!("invalid Granola JSON response: {error}"))?
        };
        let retry_after = response
            .headers
            .get(http::header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<u64>().ok())
            .map(std::time::Duration::from_secs);
        Ok(Reply {
            status: response.status.as_u16(),
            body,
            retry_after,
        })
    }

    async fn request(
        &self,
        handle: &ApiHandle,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Option<Value>> {
        let response = self.send(handle, method, path, body).await?;
        checked(response)
    }
}

fn checked(response: Reply) -> Result<Option<Value>> {
    match response.status {
        200..=299 => Ok(Some(response.body)),
        404 => Ok(None),
        429 => Err(rootcause::report!(RateLimited {
            retry_after: response.retry_after,
        })
        .into()),
        status => Err(rootcause::report!(
            "Granola API returned HTTP {status}: {}",
            error_reason(&response.body)
        )),
    }
}

/// Granola reports a key-type mismatch as a validation error on `scopes`.
fn scope_rejected(body: &Value) -> bool {
    body["code"] == "VALIDATION_ERROR"
        && body["details"]
            .as_array()
            .is_some_and(|details| details.iter().any(|d| d["field"] == "scopes"))
}

/// Granola error bodies carry a code and field issues, never credentials;
/// only those fields are surfaced so success payloads cannot leak into logs.
fn error_reason(body: &Value) -> String {
    let issues: Vec<String> = body["details"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| {
            Some(format!(
                "{}: {}",
                d["field"].as_str()?,
                d["issue"].as_str()?
            ))
        })
        .collect();
    format!(
        "{} {}",
        body["code"].as_str().unwrap_or("unknown error"),
        issues.join("; ")
    )
    .trim_end()
    .to_string()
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
        if response.status == 400 && scope_rejected(&response.body) {
            return Ok(Registration::ScopeRejected);
        }
        let body = checked(response)?.ok_or_else(|| {
            rootcause::report!("Granola webhooks are unavailable for this account")
        })?;
        #[derive(Deserialize)]
        struct Created {
            id: String,
            signing_secret: String,
        }
        let result: Created = serde_json::from_value(body)?;
        Ok(Registration::Registered(Webhook {
            id: result.id,
            secret: SigningSecret(result.signing_secret),
        }))
    }
    async fn unregister(&self, connection: &Connection) -> Result<()> {
        if let Some(id) = &connection.endpoint_id {
            let id = segment(id);
            let handle = self.handle(connection).await?;
            self.request(
                &handle,
                Method::DELETE,
                &format!("/webhook-endpoints/{id}"),
                None,
            )
            .await?;
        }
        Ok(())
    }
    async fn meeting(&self, connection: &Connection, id: &NoteId) -> Result<Option<ImportedCall>> {
        let handle = self.handle(connection).await?;
        let Some(body) = self
            .request(
                &handle,
                Method::GET,
                &format!("/notes/{}", segment(id.as_ref())),
                None,
            )
            .await?
        else {
            return Ok(None);
        };
        let note: Note = serde_json::from_value(body)?;
        if note.id.as_ref() != id.as_ref() {
            return Err(rootcause::report!("Granola returned a different meeting"));
        }
        if note.deleted_at.is_some() {
            return Ok(None);
        }
        let mut transcript = Vec::new();
        let mut cursor: Option<String> = None;
        let mut seen = HashSet::new();
        loop {
            let mut path = format!("/notes/{}/transcript", segment(id.as_ref()));
            if let Some(cursor) = &cursor {
                let query = url::form_urlencoded::Serializer::new(String::new())
                    .append_pair("cursor", cursor)
                    .finish();
                path.push('?');
                path.push_str(&query);
            }
            let response = self.send(&handle, Method::GET, &path, None).await?;
            // Workspace admins can disable transcript access independently of notes.
            if cursor.is_none() && response.status == 403 && response.body["code"] == "FORBIDDEN" {
                break;
            }
            let Some(page) = checked(response)? else {
                if cursor.is_some() {
                    return Err(rootcause::report!(
                        "Granola transcript disappeared during pagination"
                    ));
                }
                // Missing/expired transcript does not make the meeting disappear.
                break;
            };
            let page: TranscriptPage = serde_json::from_value(page)?;
            transcript.extend(page.transcript);
            if !page.has_more {
                break;
            }
            let next = page
                .cursor
                .filter(|c| !c.is_empty())
                .ok_or_else(|| rootcause::report!("Granola transcript pagination has no cursor"))?;
            if !seen.insert(next.clone()) || transcript.len() > 100_000 {
                return Err(rootcause::report!(
                    "Granola transcript pagination exceeded safe bounds"
                ));
            }
            cursor = Some(next);
            // Stay below Granola's five requests/second sustained allowance.
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        Ok(Some(map_meeting(connection, note, transcript)?))
    }
    async fn notes(&self, connection: &Connection, cursor: Option<&str>) -> Result<NotesPage> {
        let handle = self.handle(connection).await?;
        let path = {
            let mut query = url::form_urlencoded::Serializer::new(String::new());
            query.append_pair("page_size", NOTES_PAGE_SIZE);
            if let Some(cursor) = cursor {
                query.append_pair("cursor", cursor);
            }
            format!("/notes?{}", query.finish())
        };
        let body = self
            .request(&handle, Method::GET, &path, None)
            .await?
            .ok_or_else(|| rootcause::report!("Granola note listing is unavailable"))?;
        let page: ListPage = serde_json::from_value(body)?;
        let next = if page.has_more {
            let cursor = page
                .cursor
                .filter(|c| !c.is_empty())
                .ok_or_else(|| rootcause::report!("Granola note listing has no next cursor"))?;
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
    name: Option<String>,
    email: String,
}
#[derive(Deserialize)]
struct Note {
    id: NoteId,
    title: Option<String>,
    owner: Person,
    created_at: Option<DateTime<Utc>>,
    updated_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    web_url: String,
    calendar_event: Option<Value>,
    #[serde(default)]
    attendees: Vec<Person>,
    summary_markdown: Option<String>,
    summary_text: Option<String>,
}
/// A page of `GET /notes`; list items are summaries without content.
#[derive(Deserialize)]
struct ListPage {
    notes: Vec<ListedSummary>,
    #[serde(rename = "hasMore")]
    has_more: bool,
    cursor: Option<String>,
}
#[derive(Deserialize)]
struct ListedSummary {
    id: NoteId,
    deleted_at: Option<DateTime<Utc>>,
}
#[derive(Deserialize)]
struct TranscriptPage {
    transcript: Vec<Segment>,
    #[serde(rename = "hasMore")]
    has_more: bool,
    cursor: Option<String>,
}
#[derive(Deserialize)]
struct Segment {
    text: String,
    start_time: Option<DateTime<Utc>>,
    end_time: Option<DateTime<Utc>>,
    speaker: Option<Speaker>,
}
#[derive(Deserialize)]
struct Speaker {
    name: Option<String>,
    attribution: Option<String>,
    diarization_label: Option<String>,
    source: Option<String>,
}

fn map_meeting(
    connection: &Connection,
    note: Note,
    segments: Vec<Segment>,
) -> Result<ImportedCall> {
    let start = segments.iter().filter_map(|s| s.start_time).min();
    // Transcript timing is what was observed; without it, the meeting starts
    // when its calendar event was scheduled, else when its note was created,
    // so an old meeting never sorts as one held when it was imported.
    let scheduled = note
        .calendar_event
        .as_ref()
        .and_then(|event| event["scheduled_start_time"].as_str())
        .and_then(|time| DateTime::parse_from_rfc3339(time).ok())
        .map(|time| time.with_timezone(&Utc));
    let started_at = start.or(scheduled).or(note.created_at);
    let end = segments.iter().filter_map(|s| s.end_time).max();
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
            let speaker_label = segment.speaker.and_then(|s| {
                s.name
                    .or(s.diarization_label)
                    .or_else(|| match s.attribution.as_deref() {
                        Some("me") => Some(
                            note.owner
                                .name
                                .clone()
                                .unwrap_or_else(|| note.owner.email.clone()),
                        ),
                        Some("them") => Some("Other participants".into()),
                        _ => s.source,
                    })
            });
            let start_ms = segment
                .start_time
                .zip(start)
                .map(|(t, origin)| (t - origin).num_milliseconds());
            let end_ms = segment
                .end_time
                .zip(start)
                .map(|(t, origin)| (t - origin).num_milliseconds());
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
        json!(note.summary_markdown.or(note.summary_text)),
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
