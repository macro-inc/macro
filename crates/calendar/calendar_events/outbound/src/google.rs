//! Google Calendar API adapter.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use reqwest::{Client, RequestBuilder, StatusCode};
use rootcause::Report;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use service_urls::GoogleCalendarApiUrl;
use uuid::Uuid;

mod import;

use calendar_events_core::{
    ics::EventSnapshot,
    models::{
        ActorInboxes, AttendeeResponseStatus, CalendarAttendee, CalendarAttendeeInput,
        CalendarEvent, CalendarEventDraft, CalendarEventOverride, CalendarEventPatch,
        CalendarEventSource, CalendarEventUpsert, CalendarOccurrence, ConferenceChange,
        ConferenceProvider, DeferredGoogleSeries, EventReminderOverride, EventReminders,
        EventStart, EventStatus, EventTime, EventTransparency, EventType, EventVisibility,
        GoogleEventSyncBatch, GoogleSyncPlan, GoogleWatchChannel, GoogleWatchConfig, GuestPolicy,
        OccurrenceRange, OutOfOfficeProperties, ProviderCalendar, ProviderCalendarTarget,
        ProviderEventSource, ViewerCapabilities, is_system_calendar,
    },
    ports::{
        CalendarMutationProvider, CalendarProviderError, CalendarProviderErrorKind,
        CalendarRsvpScope, CalendarUpdateScope, GoogleCalendarProvider, GoogleEventSyncContext,
        ProviderImportOutcome, ProviderInstanceUpdateOutcome, ProviderInviteOutcome,
        ProviderRsvpOutcome, ProviderSeriesMutationOutcome,
    },
};

// Events.list excludes the lower end bound and ignores fractional seconds.
// A full second of padding admits points at the requested inclusive start;
// normalization still filters occurrences against the exact requested range.
const LIST_LOWER_BOUND_PADDING: chrono::Duration = chrono::Duration::seconds(1);

/// Consulted before every Google Calendar HTTP request so deployments can
/// enforce the per-user API quota. Denials surface as transient provider
/// errors, which the backfill lifecycle retries.
pub trait GoogleRequestGate: Send + Sync + 'static {
    /// Admit one provider request on behalf of the connected inbox.
    fn acquire(
        &self,
        email_link_id: Uuid,
    ) -> impl Future<Output = Result<(), CalendarProviderError>> + Send;
}

/// Gate that admits every request, for tests and unmetered environments.
#[derive(Clone, Copy, Debug, Default)]
pub struct UnmeteredGate;

impl GoogleRequestGate for UnmeteredGate {
    async fn acquire(&self, _email_link_id: Uuid) -> Result<(), CalendarProviderError> {
        Ok(())
    }
}

/// Google Calendar REST client.
#[derive(Clone)]
pub struct GoogleCalendarClient<G = UnmeteredGate> {
    client: Client,
    gate: G,
    api_base: String,
}

impl GoogleCalendarClient<UnmeteredGate> {
    /// Construct an unmetered client using the application's HTTP client.
    pub fn new(client: Client) -> Self {
        Self::with_gate(client, UnmeteredGate)
    }

    /// Construct an unmetered client for a given Google Calendar API base,
    /// such as `crates/testing/gmail_emulator`'s in a test.
    pub fn new_with_url(client: Client, api_base: String) -> Self {
        Self {
            client,
            gate: UnmeteredGate,
            api_base,
        }
    }
}

impl<G: GoogleRequestGate> GoogleCalendarClient<G> {
    /// Construct a client whose requests must pass the supplied quota gate.
    ///
    /// The API base is Google's unless `OVERRIDE_GOOGLE_CALENDAR_API_URL`
    /// names another, and a process whose override cannot be read does not
    /// start.
    pub fn with_gate(client: Client, gate: G) -> Self {
        Self {
            client,
            gate,
            api_base: GoogleCalendarApiUrl::unwrap_new().to_string(),
        }
    }

    async fn calendars(
        &self,
        access_token: &str,
        email_link_id: Uuid,
    ) -> Result<Vec<GoogleCalendar>, CalendarProviderError> {
        let mut page_token: Option<String> = None;
        let mut result = Vec::new();
        loop {
            self.gate.acquire(email_link_id).await?;
            let mut request = self
                .client
                .get(format!("{}/users/me/calendarList", self.api_base))
                .bearer_auth(access_token)
                .query(&[("maxResults", "250"), ("minAccessRole", "reader")]);
            if let Some(token) = &page_token {
                request = request.query(&[("pageToken", token)]);
            }
            let page: GoogleCalendarListResponse =
                send_google(GoogleRequestKind::AccountRead, request).await?;
            result.extend(page.items);
            page_token = page.next_page_token;
            if page_token.is_none() {
                break;
            }
        }
        Ok(result)
    }

    async fn events(
        &self,
        access_token: &str,
        email_link_id: Uuid,
        provider_calendar_id: &str,
        range: &OccurrenceRange,
        single_events: bool,
    ) -> Result<Vec<GoogleEvent>, CalendarProviderError> {
        let calendar = urlencoding::encode(provider_calendar_id);
        let mut page_token: Option<String> = None;
        let mut result = Vec::new();
        loop {
            self.gate.acquire(email_link_id).await?;
            let mut request = self
                .client
                .get(format!("{}/calendars/{calendar}/events", self.api_base))
                .bearer_auth(access_token)
                .query(&[
                    ("maxResults", "2500".to_string()),
                    ("singleEvents", single_events.to_string()),
                    ("showDeleted", "false".to_string()),
                    (
                        "timeMin",
                        (range.starts_at - LIST_LOWER_BOUND_PADDING).to_rfc3339(),
                    ),
                    ("timeMax", range.ends_at.to_rfc3339()),
                    ("timeZone", "UTC".to_string()),
                ]);
            if single_events {
                request = request.query(&[("orderBy", "startTime")]);
            }
            if let Some(token) = &page_token {
                request = request.query(&[("pageToken", token)]);
            }
            let page: GoogleEventListResponse =
                send_google(GoogleRequestKind::Read, request).await?;
            result.extend(page.items);
            page_token = page.next_page_token;
            if page_token.is_none() {
                break;
            }
        }
        Ok(result)
    }

    async fn event_changes(
        &self,
        access_token: &str,
        email_link_id: Uuid,
        provider_calendar_id: &str,
        sync_token: Option<&str>,
        window: &OccurrenceRange,
    ) -> Result<(Vec<GoogleEvent>, String), CalendarProviderError> {
        let calendar = urlencoding::encode(provider_calendar_id);
        let mut page_token: Option<String> = None;
        let mut result = Vec::new();
        loop {
            self.gate.acquire(email_link_id).await?;
            let mut request = self
                .client
                .get(format!("{}/calendars/{calendar}/events", self.api_base))
                .bearer_auth(access_token)
                .query(&[
                    ("maxResults", "2500"),
                    ("singleEvents", "false"),
                    ("showDeleted", "true"),
                ]);
            if let Some(token) = sync_token {
                // Google forbids combining a sync token with time bounds; the
                // token already encodes the ones it was minted with.
                request = request.query(&[("syncToken", token)]);
            } else {
                // The token-earning enumeration otherwise walks the entire
                // calendar history just to reach the final page. Bound the
                // past only: a timeMax would be encoded into the token and
                // silently hide events created beyond it once the maintained
                // window extends.
                request = request.query(&[(
                    "timeMin",
                    (window.starts_at - LIST_LOWER_BOUND_PADDING).to_rfc3339(),
                )]);
            }
            if let Some(token) = &page_token {
                request = request.query(&[("pageToken", token)]);
            }
            let page: GoogleEventListResponse =
                send_google(GoogleRequestKind::Read, request).await?;
            result.extend(page.items);
            page_token = page.next_page_token;
            if page_token.is_none() {
                return page
                    .next_sync_token
                    .map(|next_sync_token| (result, next_sync_token))
                    .ok_or_else(|| {
                        CalendarProviderError::new(
                            CalendarProviderErrorKind::Transient,
                            "Google Calendar change feed ended without a sync token",
                        )
                    });
            }
        }
    }

    async fn event(
        &self,
        access_token: &str,
        email_link_id: Uuid,
        provider_calendar_id: &str,
        provider_event_id: &str,
    ) -> Result<Option<GoogleEvent>, CalendarProviderError> {
        let calendar = urlencoding::encode(provider_calendar_id);
        let event = urlencoding::encode(provider_event_id);
        self.gate.acquire(email_link_id).await?;
        let response = self
            .client
            .get(format!(
                "{}/calendars/{calendar}/events/{event}",
                self.api_base
            ))
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(provider_transport_error)?;
        let status = response.status();
        if status == StatusCode::NOT_FOUND || status == StatusCode::GONE {
            return Ok(None);
        }
        if !status.is_success() {
            let body = response.text().await.map_err(provider_transport_error)?;
            return Err(provider_response_error(
                GoogleRequestKind::Read,
                status,
                &body,
            ));
        }
        response
            .json()
            .await
            .map(Some)
            .map_err(provider_transport_error)
    }

    async fn events_by_ical_uid(
        &self,
        access_token: &str,
        email_link_id: Uuid,
        provider_calendar_id: &str,
        ical_uid: &str,
    ) -> Result<Vec<GoogleEvent>, CalendarProviderError> {
        let calendar = urlencoding::encode(provider_calendar_id);
        let mut page_token: Option<String> = None;
        let mut result = Vec::new();
        loop {
            self.gate.acquire(email_link_id).await?;
            let mut request = self
                .client
                .get(format!("{}/calendars/{calendar}/events", self.api_base))
                .bearer_auth(access_token)
                .query(&[
                    ("maxResults", "2500"),
                    ("singleEvents", "false"),
                    ("showDeleted", "false"),
                    ("iCalUID", ical_uid),
                ]);
            if let Some(token) = &page_token {
                request = request.query(&[("pageToken", token)]);
            }
            let page: GoogleEventListResponse =
                send_google(GoogleRequestKind::Read, request).await?;
            result.extend(page.items);
            page_token = page.next_page_token;
            if page_token.is_none() {
                break;
            }
        }
        Ok(result)
    }

    async fn instances(
        &self,
        access_token: &str,
        email_link_id: Uuid,
        provider_calendar_id: &str,
        provider_event_id: &str,
        range: &OccurrenceRange,
    ) -> Result<Vec<GoogleEvent>, CalendarProviderError> {
        let calendar = urlencoding::encode(provider_calendar_id);
        let event = urlencoding::encode(provider_event_id);
        let mut page_token: Option<String> = None;
        let mut result = Vec::new();
        loop {
            self.gate.acquire(email_link_id).await?;
            let mut request = self
                .client
                .get(format!(
                    "{}/calendars/{calendar}/events/{event}/instances",
                    self.api_base
                ))
                .bearer_auth(access_token)
                .query(&[
                    ("maxResults", "2500".to_string()),
                    ("showDeleted", "false".to_string()),
                    ("timeMin", range.starts_at.to_rfc3339()),
                    ("timeMax", range.ends_at.to_rfc3339()),
                    ("timeZone", "UTC".to_string()),
                ]);
            if let Some(token) = &page_token {
                request = request.query(&[("pageToken", token)]);
            }
            let response = request.send().await.map_err(provider_transport_error)?;
            let status = response.status();
            if !status.is_success() {
                let body = response.text().await.map_err(provider_transport_error)?;
                let error = provider_response_error(GoogleRequestKind::Read, status, &body);
                // A missing series master is not a Google quirk to retry.
                if status == StatusCode::NOT_FOUND
                    && error.kind() == CalendarProviderErrorKind::Transient
                {
                    return Err(CalendarProviderError::new(
                        CalendarProviderErrorKind::Permanent,
                        error.message(),
                    ));
                }
                return Err(error);
            }
            let page: GoogleEventListResponse =
                response.json().await.map_err(provider_transport_error)?;
            result.extend(page.items);
            page_token = page.next_page_token;
            if page_token.is_none() {
                break;
            }
        }
        Ok(result)
    }
}

/// Whether a request reads calendar state or mutates it. An unrecognized 4xx
/// means different things for each: our read requests are well-formed, so an
/// unknown 4xx from a read is a Google-side quirk (like the undocumented 412)
/// and is retried. A mutation's unknown 4xx is a real client rejection and
/// stays permanent so it does not retry forever.
#[derive(Clone, Copy)]
enum GoogleRequestKind {
    /// A read scoped to one calendar. Retrying is safe because the backfill
    /// loop isolates a calendar that keeps failing, so a deterministic 4xx is
    /// bounded to a badge rather than the whole account.
    Read,
    /// A read at account scope (the calendar list). Nothing isolates it, so a
    /// deterministic unknown 4xx retried here would hold the account at
    /// `pending` indefinitely; it stays terminal like a mutation. The
    /// undocumented 412 is still classified retryable regardless of kind.
    AccountRead,
    Mutation,
}

async fn send_google<T: DeserializeOwned>(
    kind: GoogleRequestKind,
    request: RequestBuilder,
) -> Result<T, CalendarProviderError> {
    let response = request.send().await.map_err(provider_transport_error)?;
    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.map_err(provider_transport_error)?;
        return Err(provider_response_error(kind, status, &body));
    }
    response.json().await.map_err(provider_transport_error)
}

fn provider_transport_error(error: reqwest::Error) -> CalendarProviderError {
    // The request URL names the calendar, and a primary calendar is named
    // after its owner's address.
    CalendarProviderError::new(
        CalendarProviderErrorKind::Transient,
        format!("{:?}", error.without_url()),
    )
}

fn provider_response_error(
    request_kind: GoogleRequestKind,
    status: StatusCode,
    body: &str,
) -> CalendarProviderError {
    let payload = serde_json::from_str::<GoogleErrorResponse>(body).ok();
    let reasons: Vec<_> = payload
        .as_ref()
        .map(|payload| {
            payload
                .error
                .errors
                .iter()
                .map(|error| error.reason.as_str())
                .collect()
        })
        .unwrap_or_default();
    let kind = if reasons.contains(&"pushNotSupportedForRequestedResource") {
        CalendarProviderErrorKind::PushUnsupported
    } else if status == StatusCode::GONE || reasons.contains(&"fullSyncRequired") {
        CalendarProviderErrorKind::SyncTokenExpired
    } else if reasons.contains(&"insufficientPermissions") {
        CalendarProviderErrorKind::ReauthRequired
    } else if status == StatusCode::UNAUTHORIZED
        || status == StatusCode::REQUEST_TIMEOUT
        || status == StatusCode::TOO_MANY_REQUESTS
        // Google returns an undocumented 412 ("Precondition check failed.")
        // transiently, and we never send an If-Match, so it is never the
        // documented precondition failure. Reads already fall through to
        // retryable below, so this arm keeps a mutation's 412 retryable too.
        || status == StatusCode::PRECONDITION_FAILED
        || status.is_server_error()
        || reasons.contains(&"authError")
        || reasons.contains(&"backendError")
        || reasons.contains(&"dailyLimitExceeded")
        || reasons.contains(&"quotaExceeded")
        || reasons.contains(&"rateLimitExceeded")
        || reasons.contains(&"userRateLimitExceeded")
    {
        CalendarProviderErrorKind::Transient
    } else {
        match request_kind {
            GoogleRequestKind::Read => CalendarProviderErrorKind::Transient,
            GoogleRequestKind::AccountRead | GoogleRequestKind::Mutation => {
                CalendarProviderErrorKind::Permanent
            }
        }
    };
    let message = provider_error_message(payload.as_ref(), status, &reasons);
    CalendarProviderError::new(kind, message)
}

/// Compose the provider error message, keeping Google's `reason` strings
/// alongside the human-readable `message` so a failure is diagnosable from a
/// stored `last_error` alone.
fn provider_error_message(
    payload: Option<&GoogleErrorResponse>,
    status: StatusCode,
    reasons: &[&str],
) -> String {
    let base = payload
        .map(|payload| &payload.error.message)
        .filter(|message| !message.is_empty())
        .cloned()
        .unwrap_or_else(|| format!("Google Calendar returned HTTP {status}"));
    if reasons.is_empty() {
        base
    } else {
        format!("{base} (reasons: {})", reasons.join(", "))
    }
}

impl<G: GoogleRequestGate> GoogleCalendarProvider for GoogleCalendarClient<G> {
    #[tracing::instrument(skip(self, access_token), err)]
    async fn list_calendars(
        &self,
        access_token: &str,
        email_link_id: Uuid,
    ) -> Result<Vec<ProviderCalendar>, CalendarProviderError> {
        Ok(self
            .calendars(access_token, email_link_id)
            .await?
            .into_iter()
            .map(|calendar| ProviderCalendar {
                provider_calendar_id: calendar.id,
                name: calendar.summary,
                description: calendar.description,
                time_zone: calendar.time_zone,
                color: calendar.background_color,
                access_role: calendar.access_role,
                is_primary: calendar.primary,
                is_selected: calendar.selected,
                default_reminders: calendar
                    .default_reminders
                    .into_iter()
                    .map(Into::into)
                    .collect(),
            })
            .collect())
    }

    #[tracing::instrument(
        skip(self, access_token, context),
        fields(
            calendar_id = %context.target.calendar_id,
            system_calendar = is_system_calendar(&context.target.provider_calendar_id),
            changed_series = tracing::field::Empty,
            series_to_expand = tracing::field::Empty,
            resuming = matches!(&context.plan, GoogleSyncPlan::Resume(_)),
        ),
        err
    )]
    async fn sync_events(
        &self,
        access_token: &str,
        context: GoogleEventSyncContext,
    ) -> Result<GoogleEventSyncBatch, CalendarProviderError> {
        let target = &context.target;
        if let GoogleSyncPlan::Resume(checkpoint) = context.plan {
            let applied = AppliedChangeFeed {
                cancelled: checkpoint.cancelled.into_iter().collect(),
                series: checkpoint
                    .remaining
                    .into_iter()
                    .map(|(id, ical_uid)| {
                        (
                            id,
                            SeriesLead {
                                ical_uid,
                                ..SeriesLead::default()
                            },
                        )
                    })
                    .collect(),
                ..AppliedChangeFeed::default()
            };
            return self
                .finish_series(
                    access_token,
                    target,
                    applied,
                    checkpoint.next_sync_token,
                    checkpoint.materialized_range,
                )
                .await;
        }
        let (changes, next_sync_token, token_was_reset) = match self
            .event_changes(
                access_token,
                target.email_link_id,
                &target.provider_calendar_id,
                context.sync_token.as_deref(),
                &target.range,
            )
            .await
        {
            Ok((changes, next_sync_token)) => (changes, next_sync_token, false),
            Err(error) if error.kind() == CalendarProviderErrorKind::SyncTokenExpired => {
                let (changes, next_sync_token) = self
                    .event_changes(
                        access_token,
                        target.email_link_id,
                        &target.provider_calendar_id,
                        None,
                        &target.range,
                    )
                    .await?;
                (changes, next_sync_token, true)
            }
            Err(error) => return Err(error),
        };
        let rebuild_snapshot =
            needs_full_rebuild(&context.plan, context.sync_token.is_some(), token_was_reset);
        if rebuild_snapshot {
            tracing::info!(
                plan = ?context.plan,
                had_sync_token = context.sync_token.is_some(),
                token_was_reset,
                feed_changes = changes.len(),
                "rebuilding full Google Calendar snapshot"
            );
            let canonical_events = self
                .events(
                    access_token,
                    target.email_link_id,
                    &target.provider_calendar_id,
                    &target.range,
                    false,
                )
                .await?;
            let instances = self
                .events(
                    access_token,
                    target.email_link_id,
                    &target.provider_calendar_id,
                    &target.range,
                    true,
                )
                .await?;

            let mapped = map_snapshot(target, canonical_events, instances)
                .map_err(sync_normalization_error)?;

            return Ok(GoogleEventSyncBatch {
                deferred: None,
                upserts: mapped.upserts,
                observed_provider_event_ids: Some(mapped.observed_provider_event_ids),
                next_sync_token,
                materialized_range: Some(target.range.clone()),
                cancelled_provider_event_ids: Vec::new(),
            });
        }

        let mut applied = prepare_change_feed(target, changes)?;
        tracing::Span::current().record("changed_series", applied.series.len());
        let materialized_range =
            if let GoogleSyncPlan::ExtendTail { from, from_date } = context.plan {
                self.extend_tail(access_token, target, from, from_date, &mut applied)
                    .await?;
                Some(target.range.clone())
            } else {
                None
            };

        self.finish_series(
            access_token,
            target,
            applied,
            next_sync_token,
            materialized_range,
        )
        .await
    }

    #[tracing::instrument(skip(self, access_token, provider_calendar_id, config))]
    async fn watch_calendar(
        &self,
        access_token: &str,
        email_link_id: Uuid,
        calendar_id: Uuid,
        provider_calendar_id: &str,
        channel_id: Uuid,
        config: &GoogleWatchConfig,
    ) -> Result<GoogleWatchChannel, CalendarProviderError> {
        let calendar = urlencoding::encode(provider_calendar_id);
        self.gate.acquire(email_link_id).await?;
        let response: GoogleChannelResponse = send_google(
            GoogleRequestKind::Mutation,
            self.client
                .post(format!(
                    "{}/calendars/{calendar}/events/watch",
                    self.api_base
                ))
                .bearer_auth(access_token)
                .json(&serde_json::json!({
                    "id": channel_id.to_string(),
                    "type": "web_hook",
                    "address": config.address,
                    "token": config.token,
                })),
        )
        .await?;
        let expiration_millis: i64 = response.expiration.parse().map_err(|_| {
            CalendarProviderError::new(
                CalendarProviderErrorKind::Transient,
                "Google Calendar watch returned an unparseable expiration",
            )
        })?;
        let expires_at = DateTime::from_timestamp_millis(expiration_millis).ok_or_else(|| {
            CalendarProviderError::new(
                CalendarProviderErrorKind::Transient,
                "Google Calendar watch returned an out-of-range expiration",
            )
        })?;
        Ok(GoogleWatchChannel {
            channel_id,
            resource_id: response.resource_id,
            expires_at,
        })
    }
}

/// Feed application state shared by incremental polls and tail extension.
#[derive(Default)]
struct AppliedChangeFeed {
    upserts: Vec<CalendarEventUpsert>,
    cancelled: BTreeSet<String>,
    series: BTreeMap<String, SeriesLead>,
    upserted_singles: BTreeSet<String>,
}

enum SeriesOutcome {
    Refreshed(Box<CalendarEventUpsert>),
    Gone,
    Malformed,
}

/// Whether a held-occurrence refresh drops a series whose live occurrences all
/// fall outside the calendar's materialized window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum HeldWindowPolicy {
    /// Sync keeps held occurrences only when at least one overlaps the window.
    #[default]
    InWindowOnly,
    /// An RSVP readback keeps live held occurrences even if the organizer moved
    /// them outside the window, returning zero materialized occurrences rather
    /// than reporting a landed answer as gone.
    KeepOutOfWindow,
}

/// What a caller already holds of a series it refreshes.
#[derive(Debug, Default)]
struct SeriesLead {
    /// The master, when the change feed delivered it.
    master: Option<GoogleEvent>,
    /// The series' iCalUID, read from one of its occurrences. A calendar
    /// invited to only some occurrences holds no master, so this is how
    /// the occurrences it does hold are found.
    ical_uid: Option<String>,
    /// How to handle held occurrences that fall outside the requested window.
    window_policy: HeldWindowPolicy,
}

impl SeriesLead {
    fn occurrence(occurrence: &GoogleEvent) -> Self {
        Self {
            master: None,
            ical_uid: known_ical_uid(occurrence),
            window_policy: HeldWindowPolicy::InWindowOnly,
        }
    }
}

fn known_ical_uid(event: &GoogleEvent) -> Option<String> {
    (!event.ical_uid.is_empty()).then(|| event.ical_uid.clone())
}

fn is_live(event: &GoogleEvent) -> bool {
    event.status.as_deref() != Some("cancelled")
}

fn prepare_change_feed(
    target: &ProviderCalendarTarget,
    changes: Vec<GoogleEvent>,
) -> Result<AppliedChangeFeed, CalendarProviderError> {
    let classified = classify_changes(changes);
    let mut applied = AppliedChangeFeed {
        cancelled: classified.tombstoned_provider_event_ids,
        series: classified.refresh_masters,
        ..AppliedChangeFeed::default()
    };

    for single in classified.single_upserts {
        let provider_event_id = single.id.clone();
        let upsert = map_upsert(target, single.clone(), Vec::new(), vec![single])
            .map_err(sync_normalization_error)?;
        applied.upserts.push(upsert);
        applied.upserted_singles.insert(provider_event_id);
    }

    Ok(applied)
}

impl<G: GoogleRequestGate> GoogleCalendarClient<G> {
    /// On a refusal, keep the refused master and all later ones. Resuming
    /// reads their current masters by id, never a fresh change feed: changes
    /// after enumeration belong to the next token.
    async fn finish_series(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        mut applied: AppliedChangeFeed,
        next_sync_token: String,
        materialized_range: Option<OccurrenceRange>,
    ) -> Result<GoogleEventSyncBatch, CalendarProviderError> {
        let mut deferred = None;
        let total = applied.series.len();
        tracing::Span::current().record("series_to_expand", total);
        while let Some((master_id, lead)) = applied.series.pop_first() {
            let uid = lead
                .ical_uid
                .clone()
                .or_else(|| lead.master.as_ref().and_then(known_ical_uid));
            match self
                .refresh_series(access_token, target, &master_id, lead)
                .await
            {
                Ok(SeriesOutcome::Refreshed(upsert)) => {
                    // A master tombstone must not take held occurrences with it.
                    applied.cancelled.remove(&master_id);
                    applied.upserts.push(*upsert);
                }
                Ok(SeriesOutcome::Gone) => {
                    applied.cancelled.insert(master_id);
                }
                Ok(SeriesOutcome::Malformed) => {
                    return Err(sync_normalization_error(rootcause::report!(
                        "Google Calendar returned a malformed changed series"
                    )));
                }
                Err(error) if error.kind() == CalendarProviderErrorKind::Deferred => {
                    let mut remaining = BTreeMap::from([(master_id, uid)]);
                    for (id, lead) in applied.series {
                        remaining.insert(
                            id,
                            lead.ical_uid
                                .or_else(|| lead.master.as_ref().and_then(known_ical_uid)),
                        );
                    }
                    tracing::info!(
                        series = total,
                        remaining = remaining.len(),
                        "Google series expansion reached the inbox limit"
                    );
                    deferred = Some(DeferredGoogleSeries {
                        advanced: remaining.len() < total,
                        remaining,
                        retry_after: error.retry_after(),
                    });
                    break;
                }
                Err(error) => return Err(error),
            }
        }

        Ok(GoogleEventSyncBatch {
            deferred,
            upserts: applied.upserts,
            observed_provider_event_ids: None,
            next_sync_token,
            materialized_range,
            cancelled_provider_event_ids: applied.cancelled.into_iter().collect(),
        })
    }

    async fn refresh_series(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        series_id: &str,
        lead: SeriesLead,
    ) -> Result<SeriesOutcome, CalendarProviderError> {
        let SeriesLead {
            master,
            mut ical_uid,
            window_policy,
        } = lead;
        let mut series_id = series_id.to_owned();
        let mut master = match master {
            Some(master) => Some(master),
            None => {
                self.event(
                    access_token,
                    target.email_link_id,
                    &target.provider_calendar_id,
                    &series_id,
                )
                .await?
            }
        };
        // The id stored for an occurrence standing in for its master names
        // that occurrence; the series is its parent. Google returns a cancelled
        // occurrence with both its `recurringEventId` and `iCalUID`, so even an
        // uninvited stand-in resolves to its series and any remaining held
        // occurrences.
        if let Some(occurrence) = master.as_ref()
            && let Some(parent) = occurrence.recurring_event_id.clone()
        {
            ical_uid = known_ical_uid(occurrence).or(ical_uid);
            series_id = parent;
            master = self
                .event(
                    access_token,
                    target.email_link_id,
                    &target.provider_calendar_id,
                    &series_id,
                )
                .await?;
        }
        match master.filter(is_live) {
            Some(master) => self.refresh_from_master(access_token, target, master).await,
            None => {
                self.refresh_held_occurrences(
                    access_token,
                    target,
                    &series_id,
                    ical_uid,
                    window_policy,
                )
                .await
            }
        }
    }

    /// Google answers a calendar invited to only some occurrences of a series
    /// with no master: the calendar holds those occurrences alone. As in
    /// [`map_snapshot`], one of them stands in for the master, so the
    /// calendar keeps them until they are cancelled or it is uninvited.
    async fn refresh_held_occurrences(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        series_id: &str,
        ical_uid: Option<String>,
        window_policy: HeldWindowPolicy,
    ) -> Result<SeriesOutcome, CalendarProviderError> {
        let Some(ical_uid) = ical_uid else {
            return Ok(SeriesOutcome::Gone);
        };
        let held = self
            .held_occurrences(access_token, target, series_id, &ical_uid)
            .await?;
        let held_count = held.len();
        match map_held_occurrences(target, held, window_policy) {
            Ok(Some(upsert)) => {
                tracing::info!(
                    calendar_id = %target.calendar_id,
                    series_id,
                    stand_in = %upsert.source.details().provider_event_id,
                    held_count,
                    "series master absent; a held occurrence stands in for it"
                );
                Ok(SeriesOutcome::Refreshed(Box::new(upsert)))
            }
            Ok(None) => Ok(SeriesOutcome::Gone),
            Err(error) => {
                tracing::warn!(
                    error=?error,
                    calendar_id=%target.calendar_id,
                    series_id,
                    "rejecting malformed held occurrences of a Google Calendar series"
                );
                Ok(SeriesOutcome::Malformed)
            }
        }
    }

    /// The live occurrences of `series_id` this calendar holds.
    async fn held_occurrences(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        series_id: &str,
        ical_uid: &str,
    ) -> Result<Vec<GoogleEvent>, CalendarProviderError> {
        Ok(self
            .events_by_ical_uid(
                access_token,
                target.email_link_id,
                &target.provider_calendar_id,
                ical_uid,
            )
            .await?
            .into_iter()
            .filter(|event| {
                event.recurring_event_id.as_deref() == Some(series_id) && is_live(event)
            })
            .collect())
    }

    async fn refresh_from_master(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        master: GoogleEvent,
    ) -> Result<SeriesOutcome, CalendarProviderError> {
        let exceptions = if master.ical_uid.is_empty() {
            Vec::new()
        } else {
            self.events_by_ical_uid(
                access_token,
                target.email_link_id,
                &target.provider_calendar_id,
                &master.ical_uid,
            )
            .await?
            .into_iter()
            .filter(|event| event.recurring_event_id.is_some())
            .collect()
        };
        let instances = self
            .instances(
                access_token,
                target.email_link_id,
                &target.provider_calendar_id,
                &master.id,
                &target.range,
            )
            .await?;
        let provider_event_id = master.id.clone();
        match map_upsert(target, master, exceptions, instances) {
            Ok(upsert) => Ok(SeriesOutcome::Refreshed(Box::new(upsert))),
            Err(error) => {
                tracing::warn!(
                    error=?error,
                    calendar_id=%target.calendar_id,
                    provider_event_id,
                    "rejecting malformed changed Google Calendar series"
                );
                Ok(SeriesOutcome::Malformed)
            }
        }
    }

    /// Materialize only the window the stored coverage does not reach yet:
    /// one bounded expanded sweep of the tail, then a full-window refresh of
    /// each series that surfaced there and was not already refreshed.
    async fn extend_tail(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        from: DateTime<Utc>,
        from_date: NaiveDate,
        applied: &mut AppliedChangeFeed,
    ) -> Result<(), CalendarProviderError> {
        let tail = OccurrenceRange {
            starts_at: from,
            ends_at: target.range.ends_at,
            start_date: from_date,
            end_date: target.range.end_date,
        };
        if tail.starts_at >= tail.ends_at {
            return Ok(());
        }
        let tail_events = self
            .events(
                access_token,
                target.email_link_id,
                &target.provider_calendar_id,
                &tail,
                true,
            )
            .await?;
        let (tail_series, tail_singles) = plan_tail_refreshes(tail_events, applied);

        for single in tail_singles {
            let provider_event_id = single.id.clone();
            let upsert = map_upsert(target, single.clone(), Vec::new(), vec![single])
                .map_err(sync_normalization_error)?;
            applied.upserts.push(upsert);
            applied.upserted_singles.insert(provider_event_id);
        }

        applied.series.extend(tail_series);
        Ok(())
    }
}

/// Every mutation notifies affected guests, matching the Google Calendar
/// UI's default behavior for invitations and cancellations.
const SEND_UPDATES: (&str, &str) = ("sendUpdates", "all");

/// Google ignores `conferenceData` in a request body unless the client
/// declares conference support. Declaring it per-request, keyed off the body
/// actually carrying the field, keeps conference-free mutations on the
/// version the rest of the adapter was written against.
const CONFERENCE_DATA_VERSION: (&str, &str) = ("conferenceDataVersion", "1");

/// The conference query parameter a body requires, if any.
fn conference_query(body: &serde_json::Value) -> Option<(&'static str, &'static str)> {
    body.get("conferenceData").map(|_| CONFERENCE_DATA_VERSION)
}

/// Apply the conference parameter a body requires, if any.
fn with_conference_query(request: RequestBuilder, body: &serde_json::Value) -> RequestBuilder {
    match conference_query(body) {
        Some(parameter) => request.query(&[parameter]),
        None => request,
    }
}

impl<G: GoogleRequestGate> GoogleCalendarClient<G> {
    /// Resolve a conference Google is still generating.
    ///
    /// Meet creation is asynchronous, so a mutation echo can carry a
    /// conference whose entry points have not materialized yet — persisting
    /// that echo would store an event with a conference but no join URL. One
    /// re-read settles the common case; a slower one converges on the next
    /// sync, which Google's own push notification for this change triggers.
    async fn resolve_pending_conference(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        event: GoogleEvent,
    ) -> Result<GoogleEvent, CalendarProviderError> {
        if !conference_is_pending(event.conference_data.as_ref()) {
            return Ok(event);
        }
        let refreshed = self
            .event(
                access_token,
                target.email_link_id,
                &target.provider_calendar_id,
                &event.id,
            )
            .await?;
        Ok(refreshed.unwrap_or(event))
    }

    /// Normalize the provider echo of a mutation into a persistable upsert.
    ///
    /// Recurring series are re-read from the provider so Google stays the
    /// recurrence expansion authority, exactly like ingestion. `None` means
    /// the series master disappeared between the mutation and the refresh.
    ///
    /// The write has already landed by the time this runs, so no failure here
    /// may surface as retryable — see [`non_retryable_after_write`].
    async fn mutation_readback(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        event: GoogleEvent,
    ) -> Result<Option<CalendarEventUpsert>, CalendarProviderError> {
        self.readback_mutation(access_token, target, event)
            .await
            .map_err(non_retryable_after_write)
    }

    async fn readback_mutation(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        event: GoogleEvent,
    ) -> Result<Option<CalendarEventUpsert>, CalendarProviderError> {
        let event = self
            .resolve_pending_conference(access_token, target, event)
            .await?;
        let outcome = if let Some(master_id) = event.recurring_event_id.clone() {
            self.refresh_series(
                access_token,
                target,
                &master_id,
                SeriesLead::occurrence(&event),
            )
            .await?
        } else if !event.recurrence.is_empty() {
            let master_id = event.id.clone();
            let lead = SeriesLead {
                master: Some(event),
                ..SeriesLead::default()
            };
            self.refresh_series(access_token, target, &master_id, lead)
                .await?
        } else {
            return map_upsert(target, event.clone(), Vec::new(), vec![event])
                .map(Some)
                .map_err(mutation_normalization_error);
        };
        match outcome {
            SeriesOutcome::Refreshed(upsert) => Ok(Some(*upsert)),
            SeriesOutcome::Gone => Ok(None),
            SeriesOutcome::Malformed => Err(CalendarProviderError::new(
                CalendarProviderErrorKind::Permanent,
                "Google Calendar returned a malformed series after the mutation",
            )),
        }
    }

    async fn delete_event_raw(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        provider_event_id: &str,
    ) -> Result<(), CalendarProviderError> {
        let calendar = urlencoding::encode(&target.provider_calendar_id);
        let event = urlencoding::encode(provider_event_id);
        self.gate.acquire(target.email_link_id).await?;
        let response = self
            .client
            .delete(format!(
                "{}/calendars/{calendar}/events/{event}",
                self.api_base
            ))
            .bearer_auth(access_token)
            .query(&[SEND_UPDATES])
            .send()
            .await
            .map_err(provider_transport_error)?;
        let status = response.status();
        // An event already deleted (or cancelled) at the provider is success.
        if status.is_success() || status == StatusCode::NOT_FOUND || status == StatusCode::GONE {
            return Ok(());
        }
        let body = response.text().await.map_err(provider_transport_error)?;
        Err(provider_response_error(
            GoogleRequestKind::Mutation,
            status,
            &body,
        ))
    }

    /// Refresh a series after reshaping it, mapping the outcome for callers.
    ///
    /// The reshaping write has already landed, so no failure here may surface
    /// as retryable — see [`non_retryable_after_write`].
    async fn series_outcome(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        master_provider_event_id: &str,
    ) -> Result<ProviderSeriesMutationOutcome, CalendarProviderError> {
        self.refreshed_series_outcome(access_token, target, master_provider_event_id)
            .await
            .map_err(non_retryable_after_write)
    }

    async fn refreshed_series_outcome(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        master_provider_event_id: &str,
    ) -> Result<ProviderSeriesMutationOutcome, CalendarProviderError> {
        let outcome = self
            .refresh_series(
                access_token,
                target,
                master_provider_event_id,
                SeriesLead::default(),
            )
            .await?;
        series_mutation_outcome(outcome)
    }

    async fn patch_event_raw(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        provider_event_id: &str,
        body: serde_json::Value,
    ) -> Result<Option<GoogleEvent>, CalendarProviderError> {
        self.patch_event_checked(access_token, target, provider_event_id, body)
            .await
            .map_err(|failure| match failure {
                PatchFailure::Forbidden(error) | PatchFailure::Failed(error) => error,
            })
    }

    /// [`Self::patch_event_raw`], keeping Google's refusal of a write the
    /// account may not make on this event apart from every other failure.
    async fn patch_event_checked(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        provider_event_id: &str,
        body: serde_json::Value,
    ) -> Result<Option<GoogleEvent>, PatchFailure> {
        let calendar = urlencoding::encode(&target.provider_calendar_id);
        let event = urlencoding::encode(provider_event_id);
        self.gate.acquire(target.email_link_id).await?;
        let request = self
            .client
            .patch(format!(
                "{}/calendars/{calendar}/events/{event}",
                self.api_base
            ))
            .bearer_auth(access_token)
            .query(&[SEND_UPDATES]);
        let response = with_conference_query(request, &body)
            .json(&body)
            .send()
            .await
            .map_err(provider_transport_error)?;
        let status = response.status();
        if status == StatusCode::NOT_FOUND || status == StatusCode::GONE {
            return Ok(None);
        }
        if !status.is_success() {
            let body = response.text().await.map_err(provider_transport_error)?;
            let error = provider_response_error(GoogleRequestKind::Mutation, status, &body);
            // Rate limits and missing scopes also answer 403; they classify
            // as transient or reauth, so only a permanent 403 is a refusal.
            return Err(
                if status == StatusCode::FORBIDDEN
                    && error.kind() == CalendarProviderErrorKind::Permanent
                {
                    PatchFailure::Forbidden(error)
                } else {
                    PatchFailure::Failed(error)
                },
            );
        }
        Ok(response
            .json()
            .await
            .map(Some)
            .map_err(provider_transport_error)?)
    }
}

/// Why a provider event patch failed.
enum PatchFailure {
    /// Google refused a write the account may not make on this event.
    Forbidden(CalendarProviderError),
    /// Any other failure.
    Failed(CalendarProviderError),
}

impl From<CalendarProviderError> for PatchFailure {
    fn from(error: CalendarProviderError) -> Self {
        Self::Failed(error)
    }
}

impl<G: GoogleRequestGate> CalendarMutationProvider for GoogleCalendarClient<G> {
    #[tracing::instrument(
        skip(self, access_token, target, draft),
        fields(calendar_id = %target.calendar_id),
        err
    )]
    async fn create_event(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        draft: &CalendarEventDraft,
    ) -> Result<CalendarEventUpsert, CalendarProviderError> {
        let calendar = urlencoding::encode(&target.provider_calendar_id);
        let mut body = draft_body(draft);
        // Scope caller keys to the organizer. Hex UUIDs are valid Google base32hex IDs.
        let provider_id = draft
            .idempotency_key
            .map(|key| calendar_events_core::models::creation_provider_id(key, &target.owner_id));
        if let Some(id) = &provider_id {
            body["id"] = serde_json::json!(id);
            if let Some(existing) = self
                .event(
                    access_token,
                    target.email_link_id,
                    &target.provider_calendar_id,
                    id,
                )
                .await?
            {
                return self
                    .mutation_readback(access_token, target, existing)
                    .await?
                    .ok_or_else(|| {
                        CalendarProviderError::new(
                            CalendarProviderErrorKind::Permanent,
                            "The reserved calendar event was removed",
                        )
                    });
            }
        }
        self.gate.acquire(target.email_link_id).await?;
        let request = self
            .client
            .post(format!("{}/calendars/{calendar}/events", self.api_base))
            .bearer_auth(access_token)
            .query(&[SEND_UPDATES]);
        let response = with_conference_query(request, &body)
            .json(&body)
            .send()
            .await
            .map_err(provider_transport_error)?;
        let status = response.status();
        let created: GoogleEvent = if status == StatusCode::CONFLICT && provider_id.is_some() {
            self.event(
                access_token,
                target.email_link_id,
                &target.provider_calendar_id,
                provider_id.as_deref().unwrap_or_default(),
            )
            .await?
            .ok_or_else(|| {
                CalendarProviderError::new(
                    CalendarProviderErrorKind::Transient,
                    "Calendar creation is still converging",
                )
            })?
        } else if status.is_success() {
            response.json().await.map_err(provider_transport_error)?
        } else {
            let body = response.text().await.map_err(provider_transport_error)?;
            return Err(provider_response_error(
                GoogleRequestKind::Mutation,
                status,
                &body,
            ));
        };
        self.mutation_readback(access_token, target, created)
            .await?
            .ok_or_else(|| {
                CalendarProviderError::new(
                    CalendarProviderErrorKind::Permanent,
                    "Google Calendar dropped the event immediately after creation",
                )
            })
    }

    #[tracing::instrument(
        skip(self, access_token, target, patch),
        fields(calendar_id = %target.calendar_id),
        err
    )]
    async fn update_event(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        provider_event_id: &str,
        patch: &CalendarEventPatch,
    ) -> Result<Option<CalendarEventUpsert>, CalendarProviderError> {
        let Some(updated) = self
            .patch_event_raw(access_token, target, provider_event_id, patch_body(patch))
            .await?
        else {
            return Ok(None);
        };
        self.mutation_readback(access_token, target, updated).await
    }

    #[tracing::instrument(
        skip(self, access_token, target, patch),
        fields(calendar_id = %target.calendar_id, instance_lookup = tracing::field::Empty),
        err
    )]
    async fn update_event_instance(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        master_provider_event_id: &str,
        original_start: &str,
        patch: &CalendarEventPatch,
    ) -> Result<ProviderInstanceUpdateOutcome, CalendarProviderError> {
        let refresh_without_writing = |gone_reason: &'static str| async move {
            tracing::info!(gone_reason, "occurrence-scoped update found no occurrence");
            match self
                .refresh_series(
                    access_token,
                    target,
                    master_provider_event_id,
                    SeriesLead::default(),
                )
                .await?
            {
                SeriesOutcome::Refreshed(upsert) => {
                    Ok(ProviderInstanceUpdateOutcome::OccurrenceGone(upsert))
                }
                SeriesOutcome::Gone => Ok(ProviderInstanceUpdateOutcome::SeriesGone),
                SeriesOutcome::Malformed => Err(CalendarProviderError::new(
                    CalendarProviderErrorKind::Permanent,
                    "Google Calendar returned a malformed series after the mutation",
                )),
            }
        };
        let Some(instance_id) = self
            .instance_id_at(
                access_token,
                target,
                master_provider_event_id,
                original_start,
            )
            .await?
        else {
            return refresh_without_writing("no instance matches the occurrence key").await;
        };
        if self
            .patch_event_raw(access_token, target, &instance_id, patch_body(patch))
            .await?
            .is_none()
        {
            return refresh_without_writing("the instance vanished before the patch").await;
        }
        match self
            .series_outcome(access_token, target, master_provider_event_id)
            .await?
        {
            ProviderSeriesMutationOutcome::Applied(upsert) => {
                Ok(ProviderInstanceUpdateOutcome::Applied(upsert))
            }
            ProviderSeriesMutationOutcome::SeriesDeleted | ProviderSeriesMutationOutcome::Gone => {
                Ok(ProviderInstanceUpdateOutcome::SeriesGone)
            }
        }
    }

    #[tracing::instrument(
        skip(self, access_token, target),
        fields(calendar_id = %target.calendar_id),
        err
    )]
    async fn refresh_event(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        master_provider_event_id: &str,
    ) -> Result<Option<CalendarEventUpsert>, CalendarProviderError> {
        match self
            .refresh_series(
                access_token,
                target,
                master_provider_event_id,
                SeriesLead::default(),
            )
            .await?
        {
            SeriesOutcome::Refreshed(upsert) => Ok(Some(*upsert)),
            SeriesOutcome::Gone => Ok(None),
            SeriesOutcome::Malformed => Err(CalendarProviderError::new(
                CalendarProviderErrorKind::Permanent,
                "Google Calendar returned a malformed series",
            )),
        }
    }

    #[tracing::instrument(
        skip(self, access_token, target),
        fields(calendar_id = %target.calendar_id),
        err
    )]
    async fn delete_event(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        provider_event_id: &str,
    ) -> Result<(), CalendarProviderError> {
        self.delete_event_raw(access_token, target, provider_event_id)
            .await
    }

    #[tracing::instrument(
        skip(self, access_token, target),
        fields(calendar_id = %target.calendar_id, instance_lookup = tracing::field::Empty),
        err
    )]
    async fn delete_event_instance(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        master_provider_event_id: &str,
        original_start: &str,
    ) -> Result<ProviderSeriesMutationOutcome, CalendarProviderError> {
        let matched = self
            .instance_id_at(
                access_token,
                target,
                master_provider_event_id,
                original_start,
            )
            .await?;
        // Only a landed delete makes the refresh non-retryable; when no
        // instance matched nothing was written, so a flaky refresh may retry.
        match matched {
            Some(instance_id) => {
                self.delete_event_raw(access_token, target, &instance_id)
                    .await?;
                self.series_outcome(access_token, target, master_provider_event_id)
                    .await
            }
            None => {
                self.refreshed_series_outcome(access_token, target, master_provider_event_id)
                    .await
            }
        }
    }

    #[tracing::instrument(
        skip(self, access_token, target),
        fields(calendar_id = %target.calendar_id),
        err
    )]
    async fn truncate_recurring_event(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        master_provider_event_id: &str,
        original_start: &str,
    ) -> Result<ProviderSeriesMutationOutcome, CalendarProviderError> {
        let Some(cutoff) = parse_occurrence_start(original_start) else {
            return Err(CalendarProviderError::new(
                CalendarProviderErrorKind::Permanent,
                "the occurrence identifier is not a recognizable start",
            ));
        };
        let Some(master) = self
            .event(
                access_token,
                target.email_link_id,
                &target.provider_calendar_id,
                master_provider_event_id,
            )
            .await?
        else {
            return Ok(ProviderSeriesMutationOutcome::Gone);
        };
        // Google answers a read of a deleted or replaced series with its
        // tombstone and refuses any change to it, so there is nothing left to
        // truncate. The caller retires the source, as for a missing series.
        if master.status.as_deref() == Some("cancelled") {
            tracing::info!(
                master_provider_event_id,
                "the series is a tombstone, nothing to truncate"
            );
            return Ok(ProviderSeriesMutationOutcome::Gone);
        }
        // Removing everything from the first occurrence onward is a series
        // deletion, matching Google Calendar's own behavior.
        let master_start = google_time(&master).ok().map(|time| event_start_of(&time));
        if master_start.is_some_and(|start| !occurrence_is_after(&cutoff, &start)) {
            self.delete_event_raw(access_token, target, &master.id)
                .await?;
            return Ok(ProviderSeriesMutationOutcome::SeriesDeleted);
        }
        let truncated = truncate_recurrence_lines(&master.recurrence, &cutoff);
        let Some(updated) = self
            .patch_event_raw(
                access_token,
                target,
                &master.id,
                serde_json::json!({ "recurrence": truncated }),
            )
            .await?
        else {
            return Ok(ProviderSeriesMutationOutcome::Gone);
        };
        match self
            .mutation_readback(access_token, target, updated)
            .await?
        {
            Some(upsert) => Ok(ProviderSeriesMutationOutcome::Applied(Box::new(upsert))),
            None => Ok(ProviderSeriesMutationOutcome::Gone),
        }
    }

    #[tracing::instrument(
        skip(self, access_token, target, actor),
        fields(calendar_id = %target.calendar_id, instance_lookup = tracing::field::Empty),
        err
    )]
    async fn rsvp_event(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        master_provider_event_id: &str,
        stand_in_provider_event_id: Option<&str>,
        actor: &ActorInboxes,
        response: AttendeeResponseStatus,
        scope: &CalendarRsvpScope,
    ) -> Result<ProviderRsvpOutcome, CalendarProviderError> {
        if let Some(stand_in) = stand_in_provider_event_id
            && let Some(held) = self
                .held_without_master(access_token, target, master_provider_event_id, stand_in)
                .await?
        {
            tracing::Span::current().record("instance_lookup", "held");
            return self
                .rsvp_held_occurrences(
                    access_token,
                    target,
                    master_provider_event_id,
                    held,
                    actor,
                    response,
                    scope,
                )
                .await;
        }
        let patch_target = match scope {
            CalendarRsvpScope::All => Some(master_provider_event_id.to_string()),
            CalendarRsvpScope::ThisEvent { recurrence_id } => {
                // The occurrence being gone from the series does not doom the
                // series itself; the refresh below converges the projection.
                self.instance_id_at(
                    access_token,
                    target,
                    master_provider_event_id,
                    recurrence_id,
                )
                .await?
            }
        };
        let wrote = if let Some(provider_event_id) = &patch_target {
            match self
                .patch_actor_response(access_token, target, provider_event_id, actor, response)
                .await?
            {
                RsvpPatch::Applied => true,
                RsvpPatch::NotAttendee => return Ok(ProviderRsvpOutcome::NotAttendee),
                RsvpPatch::Gone => return Ok(ProviderRsvpOutcome::Gone),
            }
        } else {
            false
        };

        // Every scope resolves by refreshing the series from Google, which
        // owns recurrence expansion and now holds the exceptions just written.
        // Only a landed patch makes that refresh non-retryable; with no
        // occurrence to patch nothing was written, so a flaky refresh may retry.
        let outcome = if wrote {
            self.series_outcome(access_token, target, master_provider_event_id)
                .await?
        } else {
            self.refreshed_series_outcome(access_token, target, master_provider_event_id)
                .await?
        };
        Ok(rsvp_outcome(outcome))
    }

    #[tracing::instrument(
        skip(self, access_token, target, actor, guests),
        fields(calendar_id = %target.calendar_id, instance_lookup = tracing::field::Empty),
        err
    )]
    async fn add_attendees(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        master_provider_event_id: &str,
        actor: &ActorInboxes,
        guests: &[CalendarAttendeeInput],
        scope: &CalendarUpdateScope,
    ) -> Result<ProviderInviteOutcome, CalendarProviderError> {
        let provider_event_id = match scope {
            CalendarUpdateScope::All => master_provider_event_id.to_string(),
            CalendarUpdateScope::ThisEvent { recurrence_id } => {
                let instance = self
                    .instance_id_at(
                        access_token,
                        target,
                        master_provider_event_id,
                        recurrence_id,
                    )
                    .await?;
                let Some(instance) = instance else {
                    // Nothing was written; hand back the provider's current
                    // series so the vanished occurrence leaves the projection.
                    return Ok(
                        match self
                            .refreshed_series_outcome(
                                access_token,
                                target,
                                master_provider_event_id,
                            )
                            .await?
                        {
                            ProviderSeriesMutationOutcome::Applied(upsert) => {
                                ProviderInviteOutcome::OccurrenceGone(upsert)
                            }
                            ProviderSeriesMutationOutcome::SeriesDeleted
                            | ProviderSeriesMutationOutcome::Gone => ProviderInviteOutcome::Gone,
                        },
                    );
                };
                instance
            }
        };
        let wrote = match self
            .patch_new_attendees(access_token, target, &provider_event_id, actor, guests)
            .await?
        {
            InvitePatch::Applied => true,
            InvitePatch::NothingNew => false,
            InvitePatch::NotAttendee => return Ok(ProviderInviteOutcome::NotAttendee),
            InvitePatch::Forbidden(policy) => return Ok(ProviderInviteOutcome::Forbidden(policy)),
            InvitePatch::GuestListHidden(policy) => {
                return Ok(ProviderInviteOutcome::GuestListHidden(policy));
            }
            InvitePatch::Gone => return Ok(ProviderInviteOutcome::Gone),
        };
        // As for RSVPs, Google owns recurrence expansion, so every scope
        // resolves by refreshing the series; only a landed patch makes that
        // refresh non-retryable.
        let outcome = if wrote {
            self.series_outcome(access_token, target, master_provider_event_id)
                .await?
        } else {
            self.refreshed_series_outcome(access_token, target, master_provider_event_id)
                .await?
        };
        match outcome {
            ProviderSeriesMutationOutcome::Applied(upsert) => {
                Ok(ProviderInviteOutcome::Applied(upsert))
            }
            ProviderSeriesMutationOutcome::SeriesDeleted | ProviderSeriesMutationOutcome::Gone => {
                Ok(ProviderInviteOutcome::Gone)
            }
        }
    }

    #[tracing::instrument(
        skip(self, access_token, target, source),
        fields(calendar_id = %target.calendar_id),
        err
    )]
    async fn import_event(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        source: &EventSnapshot,
    ) -> Result<ProviderImportOutcome, CalendarProviderError> {
        self.import_copy(access_token, target, source).await
    }

    #[tracing::instrument(skip(self, access_token), err)]
    async fn stop_watch_channel(
        &self,
        access_token: &str,
        email_link_id: Uuid,
        channel_id: &str,
        resource_id: &str,
    ) -> Result<(), CalendarProviderError> {
        self.gate.acquire(email_link_id).await?;
        let response = self
            .client
            .post(format!("{}/channels/stop", self.api_base))
            .bearer_auth(access_token)
            .json(&serde_json::json!({
                "id": channel_id,
                "resourceId": resource_id,
            }))
            .send()
            .await
            .map_err(provider_transport_error)?;
        let status = response.status();
        // A channel Google has already forgotten is as stopped as it gets.
        if status.is_success() || status == StatusCode::NOT_FOUND || status == StatusCode::GONE {
            return Ok(());
        }
        let body = response.text().await.map_err(provider_transport_error)?;
        Err(provider_response_error(
            GoogleRequestKind::Mutation,
            status,
            &body,
        ))
    }
}

/// The occurrences of a series a calendar holds without its master.
struct HeldOccurrences {
    ical_uid: Option<String>,
    occurrences: Vec<GoogleEvent>,
}

impl<G: GoogleRequestGate> GoogleCalendarClient<G> {
    /// The occurrences of `series_id` this calendar holds when it holds no
    /// master of the series, found through `stand_in`, the occurrence
    /// standing in for it. `None` when the calendar holds the master.
    async fn held_without_master(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        series_id: &str,
        stand_in: &str,
    ) -> Result<Option<HeldOccurrences>, CalendarProviderError> {
        let master = self
            .event(
                access_token,
                target.email_link_id,
                &target.provider_calendar_id,
                series_id,
            )
            .await?;
        if master.as_ref().is_some_and(is_live) {
            return Ok(None);
        }
        let ical_uid = self
            .event(
                access_token,
                target.email_link_id,
                &target.provider_calendar_id,
                stand_in,
            )
            .await?
            .as_ref()
            .and_then(known_ical_uid);
        let occurrences = match &ical_uid {
            Some(ical_uid) => {
                self.held_occurrences(access_token, target, series_id, ical_uid)
                    .await?
            }
            None => Vec::new(),
        };
        Ok(Some(HeldOccurrences {
            ical_uid,
            occurrences,
        }))
    }

    /// Answer on the occurrences a calendar holds without their master:
    /// every one for [`CalendarRsvpScope::All`], else the one chosen.
    #[expect(
        clippy::too_many_arguments,
        reason = "the RSVP request's arguments plus what the calendar holds"
    )]
    async fn rsvp_held_occurrences(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        series_id: &str,
        held: HeldOccurrences,
        actor: &ActorInboxes,
        response: AttendeeResponseStatus,
        scope: &CalendarRsvpScope,
    ) -> Result<ProviderRsvpOutcome, CalendarProviderError> {
        let chosen = match scope {
            CalendarRsvpScope::All => held.occurrences.iter().collect::<Vec<_>>(),
            CalendarRsvpScope::ThisEvent { recurrence_id } => {
                let Some(start) = parse_occurrence_start(recurrence_id) else {
                    return Err(CalendarProviderError::new(
                        CalendarProviderErrorKind::Permanent,
                        "the occurrence identifier is not a recognizable start",
                    ));
                };
                held.occurrences
                    .iter()
                    .filter(|occurrence| originally_starts_at(occurrence, &start))
                    .collect()
            }
        };
        let mut wrote = false;
        for occurrence in chosen {
            let patch = self
                .patch_actor_response(access_token, target, &occurrence.id, actor, response)
                .await;
            let patch = if wrote {
                patch.map_err(non_retryable_after_write)?
            } else {
                patch?
            };
            match patch {
                RsvpPatch::Applied => wrote = true,
                RsvpPatch::NotAttendee if !wrote => return Ok(ProviderRsvpOutcome::NotAttendee),
                RsvpPatch::NotAttendee | RsvpPatch::Gone => {}
            }
        }
        let lead = SeriesLead {
            master: None,
            ical_uid: held.ical_uid,
            window_policy: HeldWindowPolicy::KeepOutOfWindow,
        };
        let refreshed = self
            .refresh_series(access_token, target, series_id, lead)
            .await;
        let refreshed = if wrote {
            refreshed.map_err(non_retryable_after_write)?
        } else {
            refreshed?
        };
        Ok(rsvp_outcome(series_mutation_outcome(refreshed)?))
    }
}

fn series_mutation_outcome(
    outcome: SeriesOutcome,
) -> Result<ProviderSeriesMutationOutcome, CalendarProviderError> {
    match outcome {
        SeriesOutcome::Refreshed(upsert) => Ok(ProviderSeriesMutationOutcome::Applied(upsert)),
        SeriesOutcome::Gone => Ok(ProviderSeriesMutationOutcome::Gone),
        SeriesOutcome::Malformed => Err(CalendarProviderError::new(
            CalendarProviderErrorKind::Permanent,
            "Google Calendar returned a malformed series after the mutation",
        )),
    }
}

fn rsvp_outcome(outcome: ProviderSeriesMutationOutcome) -> ProviderRsvpOutcome {
    match outcome {
        ProviderSeriesMutationOutcome::Applied(upsert) => ProviderRsvpOutcome::Applied(upsert),
        ProviderSeriesMutationOutcome::SeriesDeleted | ProviderSeriesMutationOutcome::Gone => {
            ProviderRsvpOutcome::Gone
        }
    }
}

/// Outcome of writing the connected account's response to one provider event.
enum RsvpPatch {
    Applied,
    NotAttendee,
    Gone,
}

/// Outcome of adding guests to one provider event.
enum InvitePatch {
    Applied,
    /// Every guest was already on the event; nothing was written.
    NothingNew,
    NotAttendee,
    /// Carries the policy Google reported for the event.
    Forbidden(GuestPolicy),
    /// Carries the policy Google reported for the event.
    GuestListHidden(GuestPolicy),
    Gone,
}

impl<G: GoogleRequestGate> GoogleCalendarClient<G> {
    /// Resolve one occurrence of a series to the provider id that carries it,
    /// creating no exception of its own.
    async fn instance_id_at(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        master_provider_event_id: &str,
        recurrence_id: &str,
    ) -> Result<Option<String>, CalendarProviderError> {
        let Some(start) = parse_occurrence_start(recurrence_id) else {
            return Err(CalendarProviderError::new(
                CalendarProviderErrorKind::Permanent,
                "the occurrence identifier is not a recognizable start",
            ));
        };
        // A one-day window around the occurrence bounds the lookup; the
        // exact instance is matched locally by its original start.
        let window = occurrence_window(&start);
        let near = self
            .instances(
                access_token,
                target.email_link_id,
                &target.provider_calendar_id,
                master_provider_event_id,
                &window,
            )
            .await?
            .into_iter()
            .find(|instance| originally_starts_at(instance, &start));
        if let Some(instance) = near {
            tracing::Span::current().record("instance_lookup", "near");
            return Ok(Some(instance.id));
        }
        // Google lists an instance where it is now, so one moved more than a
        // day away is outside that window. A moved occurrence is an exception,
        // listed with its series however far it moved.
        let moved = self
            .moved_instance_id(access_token, target, master_provider_event_id, &start)
            .await?;
        tracing::Span::current().record(
            "instance_lookup",
            if moved.is_some() { "moved" } else { "none" },
        );
        Ok(moved)
    }

    /// The exception of the series that replaces the occurrence at `start`.
    async fn moved_instance_id(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        master_provider_event_id: &str,
        start: &EventStart,
    ) -> Result<Option<String>, CalendarProviderError> {
        let Some(master) = self
            .event(
                access_token,
                target.email_link_id,
                &target.provider_calendar_id,
                master_provider_event_id,
            )
            .await?
        else {
            return Ok(None);
        };
        if master.ical_uid.is_empty() || master.status.as_deref() == Some("cancelled") {
            return Ok(None);
        }
        Ok(self
            .events_by_ical_uid(
                access_token,
                target.email_link_id,
                &target.provider_calendar_id,
                &master.ical_uid,
            )
            .await?
            .into_iter()
            .find(|exception| {
                exception.recurring_event_id.as_deref() == Some(master.id.as_str())
                    && exception.status.as_deref() != Some("cancelled")
                    && originally_starts_at(exception, start)
            })
            .map(|exception| exception.id))
    }

    /// Rewrite just the actor's `responseStatus` on one provider event,
    /// leaving every other attendee untouched.
    ///
    /// The patch sends `attendeesOmitted: true` with only the actor's
    /// entry, which is Google's documented mechanism for updating one
    /// participant's response. A concurrent attendee change between our
    /// read and this write cannot be overwritten by a full-array replace.
    /// The read stays: it distinguishes a vanished event from a requester
    /// who simply is not on the guest list, which the patch alone would
    /// answer by quietly adding them.
    async fn patch_actor_response(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        provider_event_id: &str,
        actor: &ActorInboxes,
        response: AttendeeResponseStatus,
    ) -> Result<RsvpPatch, CalendarProviderError> {
        let Some(current) = self
            .event(
                access_token,
                target.email_link_id,
                &target.provider_calendar_id,
                provider_event_id,
            )
            .await?
        else {
            return Ok(RsvpPatch::Gone);
        };
        // Google returns an uninvited or deleted occurrence as 200 with
        // status "cancelled" and no attendees rather than 404.
        if !is_live(&current) {
            return Ok(RsvpPatch::Gone);
        }
        let attendees: Vec<GoogleAttendee> = current.attendees.clone().unwrap_or_default();
        let Some(actor_attendee) = find_actor_attendee(&attendees, actor) else {
            return Ok(RsvpPatch::NotAttendee);
        };
        let body = rsvp_patch_body(actor_attendee, response);
        match self
            .patch_event_raw(access_token, target, provider_event_id, body)
            .await?
        {
            Some(_) => Ok(RsvpPatch::Applied),
            None => Ok(RsvpPatch::Gone),
        }
    }
}

impl<G: GoogleRequestGate> GoogleCalendarClient<G> {
    /// Add guests to one provider event, keeping every attendee already on
    /// it with their answer, and notify the new guests.
    ///
    /// The read distinguishes a vanished event from an actor who neither
    /// organizes nor attends it, supplies the list the write keeps, and
    /// carries the organizer's live guest policy: the stored one can predate
    /// it. A guest is refused when the policy does not let guests invite, and
    /// when it hides the guest list, since their copy then lists only
    /// themselves and the organizer and the write would drop everyone else.
    async fn patch_new_attendees(
        &self,
        access_token: &str,
        target: &ProviderCalendarTarget,
        provider_event_id: &str,
        actor: &ActorInboxes,
        guests: &[CalendarAttendeeInput],
    ) -> Result<InvitePatch, CalendarProviderError> {
        let Some(current) = self
            .event(
                access_token,
                target.email_link_id,
                &target.provider_calendar_id,
                provider_event_id,
            )
            .await?
        else {
            return Ok(InvitePatch::Gone);
        };
        let policy = guest_policy(&current);
        let organizes = current
            .organizer
            .as_ref()
            .and_then(|organizer| organizer.email.as_deref())
            .is_some_and(|email| actor.matches(email));
        let attendees = current.attendees.unwrap_or_default();
        if !organizes {
            if find_actor_attendee(&attendees, actor).is_none() {
                return Ok(InvitePatch::NotAttendee);
            }
            if !(policy.can_modify || policy.can_invite_others) {
                return Ok(InvitePatch::Forbidden(policy));
            }
            if !policy.can_see_other_guests {
                return Ok(InvitePatch::GuestListHidden(policy));
            }
        }
        let listed: HashSet<String> = attendees
            .iter()
            .filter_map(|attendee| attendee.email.as_deref())
            .map(str::to_ascii_lowercase)
            .collect();
        let additions: Vec<CalendarAttendeeInput> = guests
            .iter()
            .filter(|guest| !listed.contains(&guest.email.trim().to_ascii_lowercase()))
            .cloned()
            .collect();
        if additions.is_empty() {
            return Ok(InvitePatch::NothingNew);
        }
        match self
            .patch_event_checked(
                access_token,
                target,
                provider_event_id,
                invite_attendees_body(&attendees, &additions),
            )
            .await
        {
            Ok(Some(_)) => Ok(InvitePatch::Applied),
            Ok(None) => Ok(InvitePatch::Gone),
            Err(PatchFailure::Forbidden(error)) => {
                tracing::warn!(error = ?error, "Google refused to add guests to the event");
                Ok(InvitePatch::Forbidden(GuestPolicy {
                    can_modify: false,
                    can_invite_others: false,
                    ..policy
                }))
            }
            Err(PatchFailure::Failed(error)) => Err(error),
        }
    }
}

/// Body adding guests while keeping everyone already on the event.
///
/// Google's `attendeesOmitted` mode only updates attendees already on the
/// event and refuses new ones (`omittedAttendeesSpecified`), so the patch
/// carries the whole list: every attendee Google returned, unchanged so their
/// answers, comments, and other fields survive, then the new guests. With
/// `sendUpdates=all` Google invites the new guests.
fn invite_attendees_body(
    current: &[GoogleAttendee],
    additions: &[CalendarAttendeeInput],
) -> serde_json::Value {
    let mut attendees: Vec<serde_json::Value> = current
        .iter()
        .map(|attendee| serde_json::json!(attendee))
        .collect();
    if let serde_json::Value::Array(new) = google_attendees_body(additions) {
        attendees.extend(new);
    }
    serde_json::json!({ "attendees": attendees })
}

/// Parse a stored occurrence key (RFC 3339 instant or local date).
fn parse_occurrence_start(value: &str) -> Option<EventStart> {
    if let Ok(instant) = DateTime::parse_from_rfc3339(value) {
        return Some(EventStart::Timed(instant.with_timezone(&Utc)));
    }
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .ok()
        .map(EventStart::AllDay)
}

fn start_instant(start: &EventStart) -> DateTime<Utc> {
    match start {
        EventStart::Timed(instant) => *instant,
        EventStart::AllDay(date) => date
            .and_hms_opt(0, 0, 0)
            .expect("midnight is a valid time")
            .and_utc(),
    }
}

fn event_start_of(time: &EventTime) -> EventStart {
    match time {
        EventTime::Timed { starts_at, .. } => EventStart::Timed(*starts_at),
        EventTime::AllDay { start_date, .. } => EventStart::AllDay(*start_date),
    }
}

fn occurrence_is_after(cutoff: &EventStart, master_start: &EventStart) -> bool {
    start_instant(cutoff) > start_instant(master_start)
}

/// One-day range around an occurrence, bounding an exact-instance lookup.
fn occurrence_window(start: &EventStart) -> OccurrenceRange {
    let instant = start_instant(start);
    let date = match start {
        EventStart::Timed(instant) => instant.date_naive(),
        EventStart::AllDay(date) => *date,
    };
    OccurrenceRange {
        starts_at: instant - chrono::Duration::days(1),
        ends_at: instant + chrono::Duration::days(1),
        start_date: date - chrono::Duration::days(1),
        end_date: date + chrono::Duration::days(1),
    }
}

/// Whether `instance` stands for the occurrence the series rule puts at
/// `start`, wherever it was moved.
fn originally_starts_at(instance: &GoogleEvent, start: &EventStart) -> bool {
    instance
        .original_start_time
        .as_ref()
        .and_then(google_start)
        .is_some_and(|candidate| candidate == *start)
}

/// Rewrite a recurrence property list to end just before `cutoff`,
/// replacing any existing `UNTIL` or `COUNT` bound.
fn truncate_recurrence_lines(lines: &[String], cutoff: &EventStart) -> Vec<String> {
    let until = match cutoff {
        EventStart::Timed(instant) => (*instant - chrono::Duration::seconds(1))
            .format("%Y%m%dT%H%M%SZ")
            .to_string(),
        EventStart::AllDay(date) => (*date - chrono::Duration::days(1))
            .format("%Y%m%d")
            .to_string(),
    };
    lines
        .iter()
        .map(|line| {
            let Some(params) = line.strip_prefix("RRULE:") else {
                return line.clone();
            };
            let mut kept: Vec<&str> = params
                .split(';')
                .filter(|param| {
                    let upper = param.to_ascii_uppercase();
                    !upper.starts_with("UNTIL=") && !upper.starts_with("COUNT=")
                })
                .collect();
            let until_param = format!("UNTIL={until}");
            kept.push(&until_param);
            format!("RRULE:{}", kept.join(";"))
        })
        .collect()
}

/// A read that runs after a mutation has already landed must never surface as
/// retryable: the caller's retry would re-apply the write. `create_event`
/// carries no idempotency key, so it would POST a duplicate event, and a
/// re-sent patch re-notifies every guest. The write is in Google either way.
/// The next sync converges the projection, so the demotion loses nothing.
/// A reauthorization signal is kept — retrying would not help it either, and
/// the caller maps it to a reauth prompt rather than a retry.
fn non_retryable_after_write(error: CalendarProviderError) -> CalendarProviderError {
    match error.kind() {
        CalendarProviderErrorKind::Transient
        | CalendarProviderErrorKind::SyncTokenExpired
        | CalendarProviderErrorKind::Deferred => CalendarProviderError::new(
            CalendarProviderErrorKind::Permanent,
            format!(
                "Google Calendar applied the change but has not returned it yet, refresh to see it: {}",
                error.message()
            ),
        ),
        CalendarProviderErrorKind::Permanent
        | CalendarProviderErrorKind::ReauthRequired
        | CalendarProviderErrorKind::PushUnsupported => error,
    }
}

fn mutation_normalization_error(error: Report) -> CalendarProviderError {
    CalendarProviderError::new(
        CalendarProviderErrorKind::Permanent,
        format!("Google Calendar returned a malformed event after the mutation: {error:?}"),
    )
}

/// Reject the whole calendar batch so neither its token nor its coverage can
/// advance past an event that has not been represented successfully.
fn sync_normalization_error(error: Report) -> CalendarProviderError {
    CalendarProviderError::new(
        CalendarProviderErrorKind::Transient,
        format!("Google Calendar snapshot could not be fully normalized: {error:?}"),
    )
}

fn google_response_status(status: AttendeeResponseStatus) -> &'static str {
    match status {
        AttendeeResponseStatus::NeedsAction => "needsAction",
        AttendeeResponseStatus::Accepted => "accepted",
        AttendeeResponseStatus::Declined => "declined",
        AttendeeResponseStatus::Tentative => "tentative",
    }
}

fn find_actor_attendee<'a>(
    attendees: &'a [GoogleAttendee],
    actor: &ActorInboxes,
) -> Option<&'a GoogleAttendee> {
    attendees.iter().find(|attendee| {
        attendee
            .email
            .as_deref()
            .is_some_and(|email| actor.matches(email))
    })
}

/// Body updating only the connected attendee's response: `attendeesOmitted`
/// tells Google the array is partial, so other attendees survive untouched.
fn rsvp_patch_body(
    self_attendee: &GoogleAttendee,
    response: AttendeeResponseStatus,
) -> serde_json::Value {
    let mut entry = self_attendee.clone();
    entry.response_status = Some(google_response_status(response).to_string());
    serde_json::json!({
        "attendeesOmitted": true,
        "attendees": [entry],
    })
}

/// Serialize an event time as Google `start`/`end` objects. The unused shape
/// is set to an explicit `null` so a patch can switch between timed and
/// all-day; inserts ignore the nulls.
fn google_time_body(time: &EventTime) -> (serde_json::Value, serde_json::Value) {
    match time {
        EventTime::Timed {
            starts_at,
            ends_at,
            time_zone,
        } => {
            let mut start = serde_json::json!({
                "dateTime": starts_at.to_rfc3339(),
                "date": null,
            });
            let mut end = serde_json::json!({
                "dateTime": ends_at.to_rfc3339(),
                "date": null,
            });
            if let Some(time_zone) = time_zone {
                start["timeZone"] = serde_json::Value::String(time_zone.clone());
                end["timeZone"] = serde_json::Value::String(time_zone.clone());
            }
            (start, end)
        }
        EventTime::AllDay {
            start_date,
            end_date,
        } => (
            serde_json::json!({ "date": start_date.to_string(), "dateTime": null }),
            serde_json::json!({ "date": end_date.to_string(), "dateTime": null }),
        ),
    }
}

fn google_attendees_body(attendees: &[CalendarAttendeeInput]) -> serde_json::Value {
    attendees
        .iter()
        .map(|attendee| {
            let mut entry = serde_json::json!({
                "email": attendee.email,
                "optional": attendee.is_optional,
            });
            if let Some(status) = attendee.response_status {
                entry["responseStatus"] =
                    serde_json::Value::String(google_response_status(status).to_string());
            }
            entry
        })
        .collect()
}

/// Map an optional user-supplied text field: empty clears the provider value.
fn google_text_body(value: &str) -> serde_json::Value {
    if value.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::Value::String(value.to_string())
    }
}

fn draft_body(draft: &CalendarEventDraft) -> serde_json::Value {
    let (start, end) = google_time_body(&draft.time);
    let mut body = serde_json::json!({
        "summary": draft.title,
        "start": start,
        "end": end,
    });
    if let Some(description) = &draft.description {
        body["description"] = google_text_body(description);
    }
    if let Some(location) = &draft.location {
        body["location"] = google_text_body(location);
    }
    if !draft.attendees.is_empty() {
        body["attendees"] = google_attendees_body(&draft.attendees);
    }
    if !draft.recurrence_lines.is_empty() {
        body["recurrence"] = serde_json::json!(draft.recurrence_lines);
    }
    if let Some(visibility) = draft.visibility {
        body["visibility"] = serde_json::Value::String(visibility.as_str().to_string());
    }
    if let Some(transparency) = draft.transparency {
        body["transparency"] = serde_json::Value::String(transparency.as_str().to_string());
    }
    if let Some(reminders) = &draft.reminders {
        body["reminders"] = google_reminders_body(reminders);
    }
    if let Some(conference) = draft.conference {
        body["conferenceData"] = google_conference_body(conference);
    }
    // An out-of-office event must declare its type, block availability, and
    // carry its decline properties, so this overrides any transparency set
    // above. The type is immutable, so it is only ever written on creation.
    if let Some(out_of_office) = &draft.out_of_office {
        body["eventType"] = serde_json::Value::String("outOfOffice".to_string());
        body["transparency"] =
            serde_json::Value::String(EventTransparency::Opaque.as_str().to_string());
        body["outOfOfficeProperties"] = google_out_of_office_body(out_of_office);
    }
    if let Some(policy) = draft.guest_policy {
        google_guest_policy_body(&mut body, policy);
    }
    body
}

/// Write the three guest switches, so the stored copy reflects all of them.
fn google_guest_policy_body(body: &mut serde_json::Value, policy: GuestPolicy) {
    body["guestsCanModify"] = serde_json::Value::Bool(policy.can_modify);
    body["guestsCanInviteOthers"] = serde_json::Value::Bool(policy.can_invite_others);
    body["guestsCanSeeOtherGuests"] = serde_json::Value::Bool(policy.can_see_other_guests);
}

/// Serialize the `outOfOfficeProperties` block Google requires on an
/// out-of-office event.
fn google_out_of_office_body(properties: &OutOfOfficeProperties) -> serde_json::Value {
    let mut body = serde_json::json!({
        "autoDeclineMode": properties.auto_decline_mode.as_google_str(),
    });
    if let Some(decline_message) = &properties.decline_message {
        body["declineMessage"] = serde_json::Value::String(decline_message.clone());
    }
    body
}

fn google_reminders_body(reminders: &EventReminders) -> serde_json::Value {
    serde_json::json!({
        "useDefault": reminders.use_default,
        "overrides": reminders
            .overrides
            .iter()
            .map(|reminder| {
                serde_json::json!({
                    "method": reminder.method,
                    "minutes": reminder.minutes,
                })
            })
            .collect::<Vec<_>>(),
    })
}

/// Build the `conferenceData` write for a requested conference change.
///
/// Google generates Meet conferences asynchronously from a `createRequest`,
/// whose `requestId` is the idempotency key: reusing one makes Google ignore
/// the request, so every attach mints a fresh identifier. An explicit JSON
/// null is how the API expresses detachment.
fn google_conference_body(change: ConferenceChange) -> serde_json::Value {
    match change {
        ConferenceChange::ProviderDefault
        | ConferenceChange::MicrosoftTeams
        | ConferenceChange::GoogleMeet => serde_json::json!({
            "createRequest": {
                "requestId": Uuid::new_v4().to_string(),
                "conferenceSolutionKey": { "type": "hangoutsMeet" },
            }
        }),
        ConferenceChange::Removed => serde_json::Value::Null,
    }
}

fn patch_body(patch: &CalendarEventPatch) -> serde_json::Value {
    let mut body = serde_json::json!({});
    if let Some(title) = &patch.title {
        body["summary"] = google_text_body(title);
    }
    if let Some(description) = &patch.description {
        body["description"] = google_text_body(description);
    }
    if let Some(location) = &patch.location {
        body["location"] = google_text_body(location);
    }
    if let Some(time) = &patch.time {
        let (start, end) = google_time_body(time);
        body["start"] = start;
        body["end"] = end;
    }
    if let Some(attendees) = &patch.attendees {
        body["attendees"] = google_attendees_body(attendees);
    }
    if let Some(recurrence_lines) = &patch.recurrence_lines {
        body["recurrence"] = serde_json::json!(recurrence_lines);
    }
    if let Some(visibility) = patch.visibility {
        body["visibility"] = serde_json::Value::String(visibility.as_str().to_string());
    }
    if let Some(transparency) = patch.transparency {
        body["transparency"] = serde_json::Value::String(transparency.as_str().to_string());
    }
    if let Some(reminders) = &patch.reminders {
        body["reminders"] = google_reminders_body(reminders);
    }
    if let Some(conference) = patch.conference {
        body["conferenceData"] = google_conference_body(conference);
    }
    // The event type itself is immutable; only the decline properties of an
    // already out-of-office event can change.
    if let Some(out_of_office) = &patch.out_of_office {
        body["outOfOfficeProperties"] = google_out_of_office_body(out_of_office);
    }
    if let Some(policy) = patch.guest_policy {
        google_guest_policy_body(&mut body, policy);
    }
    body
}

/// Whether this run must rebuild the complete bounded snapshot instead of
/// applying the change feed. ExtendTail deliberately stays out of this set:
/// it applies the feed and then materializes only the uncovered tail.
fn needs_full_rebuild(plan: &GoogleSyncPlan, has_sync_token: bool, token_was_reset: bool) -> bool {
    matches!(plan, GoogleSyncPlan::FullSnapshot) || !has_sync_token || token_was_reset
}

/// Split a tail sweep into series needing a refresh and standalone events to
/// upsert, skipping anything already in the change feed.
fn plan_tail_refreshes(
    tail_events: Vec<GoogleEvent>,
    applied: &AppliedChangeFeed,
) -> (BTreeMap<String, SeriesLead>, Vec<GoogleEvent>) {
    let mut series = BTreeMap::new();
    let mut singles = Vec::new();
    let mut seen_singles = BTreeSet::new();
    for event in tail_events {
        if let Some(master_id) = &event.recurring_event_id {
            if !applied.series.contains_key(master_id) && !applied.cancelled.contains(master_id) {
                series
                    .entry(master_id.clone())
                    .or_insert_with(|| SeriesLead::occurrence(&event));
            }
        } else if !applied.upserted_singles.contains(&event.id)
            && !applied.cancelled.contains(&event.id)
            && seen_singles.insert(event.id.clone())
        {
            singles.push(event);
        }
    }
    (series, singles)
}

#[derive(Default)]
struct ClassifiedChanges {
    /// Events the feed reported deleted; a master id also retires its
    /// expanded instances during the fenced per-calendar commit.
    tombstoned_provider_event_ids: BTreeSet<String>,
    /// Recurring series needing a bounded refresh, keyed by master id and
    /// carrying what the feed already delivered of each.
    refresh_masters: BTreeMap<String, SeriesLead>,
    /// Changed standalone events whose feed payload is the whole update.
    single_upserts: Vec<GoogleEvent>,
}

fn classify_changes(changes: Vec<GoogleEvent>) -> ClassifiedChanges {
    let mut classified = ClassifiedChanges::default();
    for change in changes {
        let is_cancelled = change.status.as_deref() == Some("cancelled");
        match (&change.recurring_event_id, is_cancelled) {
            (Some(master_id), _) => {
                // Created, modified, or cancelled exceptions all resolve by
                // refreshing their series from the provider.
                let lead = classified
                    .refresh_masters
                    .entry(master_id.clone())
                    .or_default();
                if lead.ical_uid.is_none() {
                    lead.ical_uid = known_ical_uid(&change);
                }
            }
            (None, true) => {
                classified.tombstoned_provider_event_ids.insert(change.id);
            }
            (None, false) if !change.recurrence.is_empty() => {
                let lead = classified
                    .refresh_masters
                    .entry(change.id.clone())
                    .or_default();
                lead.master = Some(change);
            }
            (None, false) => classified.single_upserts.push(change),
        }
    }
    classified
}

struct MappedGoogleSnapshot {
    upserts: Vec<CalendarEventUpsert>,
    observed_provider_event_ids: Vec<String>,
}

fn map_snapshot(
    target: &ProviderCalendarTarget,
    canonical_events: Vec<GoogleEvent>,
    instances: Vec<GoogleEvent>,
) -> Result<MappedGoogleSnapshot, Report> {
    let mut occurrences: BTreeMap<String, Vec<GoogleEvent>> = BTreeMap::new();
    for instance in instances {
        if instance.status.as_deref() == Some("cancelled") {
            continue;
        }
        occurrences
            .entry(instance.ical_uid.clone())
            .or_default()
            .push(instance);
    }

    let mut exceptions: BTreeMap<String, Vec<GoogleEvent>> = BTreeMap::new();
    let mut masters = BTreeMap::new();
    for event in canonical_events {
        if event.status.as_deref() == Some("cancelled") {
            continue;
        }
        if event.recurring_event_id.is_some() {
            exceptions
                .entry(event.ical_uid.clone())
                .or_default()
                .push(event);
        } else {
            masters.insert(event.ical_uid.clone(), event);
        }
    }

    // Google can omit a master outside the requested window while still
    // returning one expanded instance. Preserve identity by using that
    // instance as a read-only canonical fallback.
    for (uid, uid_instances) in &occurrences {
        if !masters.contains_key(uid)
            && let Some(instance) = stand_in_for_absent_master(uid_instances)
        {
            masters.insert(uid.clone(), instance.clone());
        }
    }

    let observed_provider_event_ids = masters
        .values()
        .map(|master| master.id.clone())
        .collect::<Vec<_>>();
    let upserts = masters
        .into_iter()
        .map(|(uid, master)| {
            map_upsert(
                target,
                master,
                exceptions.remove(&uid).unwrap_or_default(),
                occurrences.remove(&uid).unwrap_or_default(),
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    for exception in exceptions.into_values().flatten() {
        // A moved exception can be returned by the unexpanded feed even when
        // its current interval is outside the expanded window. Its absence
        // there is expected; an in-window orphan is missing coverage.
        if google_time(&exception)?.overlaps(&target.range) {
            return Err(rootcause::report!(
                "Google Calendar snapshot has an in-window exception without a master or expanded instance"
            ));
        }
    }
    Ok(MappedGoogleSnapshot {
        upserts,
        observed_provider_event_ids,
    })
}

/// The occurrence standing in for a series master Google does not return:
/// the earliest one, so a full snapshot and a series refresh pick the same.
fn stand_in_for_absent_master(occurrences: &[GoogleEvent]) -> Option<&GoogleEvent> {
    occurrences.iter().min_by_key(|occurrence| {
        (
            google_time(occurrence)
                .ok()
                .map(|time| time.occurrence_key()),
            occurrence.id.as_str(),
        )
    })
}

/// The series record of a calendar holding only `held` occurrences of it,
/// or `None` when none qualifies under `window_policy`.
fn map_held_occurrences(
    target: &ProviderCalendarTarget,
    held: Vec<GoogleEvent>,
    window_policy: HeldWindowPolicy,
) -> Result<Option<CalendarEventUpsert>, Report> {
    let mut in_window = Vec::new();
    for occurrence in &held {
        if google_time(occurrence)?.overlaps(&target.range) {
            in_window.push(occurrence.clone());
        }
    }
    let stand_in = stand_in_for_absent_master(&in_window).or_else(|| match window_policy {
        HeldWindowPolicy::InWindowOnly => None,
        HeldWindowPolicy::KeepOutOfWindow => stand_in_for_absent_master(&held),
    });
    let Some(stand_in) = stand_in.cloned() else {
        return Ok(None);
    };
    map_upsert(target, stand_in, held, in_window).map(Some)
}

fn map_upsert(
    target: &ProviderCalendarTarget,
    master: GoogleEvent,
    exceptions: Vec<GoogleEvent>,
    instances: Vec<GoogleEvent>,
) -> Result<CalendarEventUpsert, Report> {
    let event_id = Uuid::now_v7();
    let time = google_time(&master)?;
    let created_at = parse_datetime(master.created.as_deref()).unwrap_or_else(Utc::now);
    let updated_at = parse_datetime(master.updated.as_deref()).unwrap_or(created_at);
    let source = CalendarEventSource::Google(ProviderEventSource {
        automatic_decline: None,
        binding: None,
        email_link_id: target.email_link_id,
        account_id: target.account_id,
        calendar_id: target.calendar_id,
        observed_access_role: target.observed_access_role.clone(),
        provider_event_id: master.id.clone(),
        provider_recurring_event_id: master.recurring_event_id.clone(),
        provider_etag: master.etag.clone(),
        raw_payload: serde_json::to_value(&master).map_err(report)?,
    });
    let join_url = master
        .hangout_link
        .clone()
        .or_else(|| conference_url(master.conference_data.as_ref()));
    let event = CalendarEvent {
        id: event_id,
        owner_id: target.owner_id.clone(),
        ical_uid: master.ical_uid.clone(),
        calendar_id: Some(target.calendar_id),
        sources: Vec::new(),
        title: master.summary.clone().unwrap_or_default(),
        description: master.description.clone(),
        location: master.location.clone(),
        status: google_status(master.status.as_deref()),
        visibility: google_visibility(master.visibility.as_deref()),
        transparency: google_transparency(master.transparency.as_deref()),
        event_type: google_event_type(master.event_type.as_deref()),
        time,
        recurrence_lines: master.recurrence.clone(),
        organizer_email: master
            .organizer
            .as_ref()
            .and_then(|value| value.email.clone()),
        organizer_name: master
            .organizer
            .as_ref()
            .and_then(|value| value.display_name.clone()),
        creator_email: master
            .creator
            .as_ref()
            .and_then(|value| value.email.clone()),
        creator_name: master
            .creator
            .as_ref()
            .and_then(|value| value.display_name.clone()),
        color_id: master.color_id.clone(),
        conference_provider: conference_provider(
            master.conference_data.as_ref(),
            join_url.is_some(),
        ),
        conference_url: join_url,
        sequence: master.sequence.map(google_sequence).unwrap_or_default(),
        is_read_only: target.is_read_only,
        attendees: master
            .attendees
            .clone()
            .unwrap_or_default()
            .into_iter()
            .filter_map(map_attendee)
            .collect(),
        reminders: map_reminders(master.reminders.as_ref()),
        guest_policy: guest_policy(&master),
        is_snapshot: import::is_snapshot(&master, &target.provider_calendar_id),
        viewer_can: ViewerCapabilities::NONE,
        created_at,
        updated_at,
    };

    let mut overrides = Vec::new();
    for exception in exceptions {
        // Google omits times on cancelled exceptions. The occurrence snapshot
        // already excludes them, so a cancellation is not a coverage gap.
        if exception.status.as_deref() == Some("cancelled") {
            continue;
        }
        let original = exception
            .original_start_time
            .as_ref()
            .and_then(google_start)
            .ok_or_else(|| {
                rootcause::report!(
                    "Google recurring exception {} has an invalid original start",
                    exception.id
                )
            })?;
        let time = google_time(&exception)?;
        overrides.push(CalendarEventOverride {
            reminders: None,
            automatic_decline: None,
            sequence: exception.sequence.map(google_sequence),
            source_updated_at: parse_datetime(exception.updated.as_deref()),
            recurrence_id: original.occurrence_key(),
            original_time: original,
            time,
            title: exception.summary,
            description: exception.description,
            location: exception.location,
            color_id: (exception.color_id != event.color_id)
                .then(|| exception.color_id.unwrap_or_default()),
            status: Some(google_status(exception.status.as_deref())),
            visibility: exception
                .visibility
                .as_deref()
                .map(|value| google_visibility(Some(value))),
            transparency: exception
                .transparency
                .as_deref()
                .map(|value| google_transparency(Some(value))),
            attendees: exception
                .attendees
                .map(|attendees| attendees.into_iter().filter_map(map_attendee).collect()),
        });
    }

    let mut occurrences = BTreeMap::<String, CalendarOccurrence>::new();
    for instance in instances {
        // Cancellation tombstones need no interval and never block time.
        if instance.status.as_deref() == Some("cancelled") {
            continue;
        }
        let time = google_time(&instance)?;
        let original_start = instance
            .original_start_time
            .as_ref()
            .map(|value| {
                google_start(value).ok_or_else(|| {
                    rootcause::report!(
                        "Google recurring instance {} has an invalid original start",
                        instance.id
                    )
                })
            })
            .transpose()?;
        if instance.recurring_event_id.is_some() && original_start.is_none() {
            return Err(rootcause::report!(
                "Google recurring instance {} has no original start",
                instance.id
            ));
        }
        if !time.overlaps(&target.range) {
            continue;
        }
        let occurrence_key = original_start
            .as_ref()
            .map(|start| start.occurrence_key())
            .unwrap_or_else(|| time.occurrence_key());
        // Repeated live instances can result from pagination overlap. Keep
        // the first representation of an original occurrence as before.
        occurrences
            .entry(occurrence_key.clone())
            .or_insert(CalendarOccurrence {
                event_id,
                occurrence_key,
                recurrence_id: original_start.map(|start| start.occurrence_key()),
                time,
                is_cancelled: false,
            });
    }
    let occurrences = occurrences.into_values().collect();

    Ok(CalendarEventUpsert {
        event,
        source,
        overrides,
        occurrences,
    })
}

fn google_time(event: &GoogleEvent) -> Result<EventTime, Report> {
    let start = event
        .start
        .as_ref()
        .ok_or_else(|| rootcause::report!("Google event {} has no start", event.id))?;
    let end = event
        .end
        .as_ref()
        .ok_or_else(|| rootcause::report!("Google event {} has no end", event.id))?;
    let time = match (
        start.date_time.as_deref(),
        end.date_time.as_deref(),
        start.date.as_deref(),
        end.date.as_deref(),
    ) {
        (Some(start_value), Some(end_value), _, _) => EventTime::Timed {
            starts_at: DateTime::parse_from_rfc3339(start_value)
                .map_err(report)?
                .with_timezone(&Utc),
            ends_at: DateTime::parse_from_rfc3339(end_value)
                .map_err(report)?
                .with_timezone(&Utc),
            time_zone: start.time_zone.clone(),
        },
        (_, _, Some(start_value), Some(end_value)) => {
            let start_date = NaiveDate::parse_from_str(start_value, "%Y-%m-%d").map_err(report)?;
            let mut end_date = NaiveDate::parse_from_str(end_value, "%Y-%m-%d").map_err(report)?;
            // Imported Google events can use the same date for both ends.
            // Represent that day with an exclusive end; retain Google's
            // original dates in the source payload without writing them back.
            if end_date == start_date {
                end_date = end_date.succ_opt().ok_or_else(|| {
                    rootcause::report!("Google event {} has an out-of-range all-day end", event.id)
                })?;
                tracing::debug!(
                    provider_event_id = %event.id,
                    "normalized a Google all-day event with matching dates"
                );
            }
            EventTime::AllDay {
                start_date,
                end_date,
            }
        }
        _ => {
            return Err(rootcause::report!(
                "Google event {} has mixed or missing time fields",
                event.id
            ));
        }
    };
    if !time.is_valid() {
        return Err(rootcause::report!(
            "Google event {} has an invalid interval",
            event.id
        ));
    }
    Ok(time)
}

fn google_start(value: &GoogleEventDateTime) -> Option<EventStart> {
    if let Some(date_time) = &value.date_time {
        DateTime::parse_from_rfc3339(date_time)
            .ok()
            .map(|value| EventStart::Timed(value.with_timezone(&Utc)))
    } else {
        value.date.as_deref().and_then(|date| {
            NaiveDate::parse_from_str(date, "%Y-%m-%d")
                .ok()
                .map(EventStart::AllDay)
        })
    }
}

/// Google omits each guest switch while it holds its default.
fn guest_policy(event: &GoogleEvent) -> GuestPolicy {
    let default = GuestPolicy::default();
    GuestPolicy {
        can_modify: event.guests_can_modify.unwrap_or(default.can_modify),
        can_invite_others: event
            .guests_can_invite_others
            .unwrap_or(default.can_invite_others),
        can_see_other_guests: event
            .guests_can_see_other_guests
            .unwrap_or(default.can_see_other_guests),
    }
}

/// An absent `reminders` field means the calendar defaults apply — the same
/// resolution Google performs, so a calendar with no defaults fires nothing.
fn map_reminders(value: Option<&GoogleEventReminders>) -> EventReminders {
    value.map_or_else(EventReminders::default, |reminders| EventReminders {
        use_default: reminders.use_default,
        overrides: reminders
            .overrides
            .iter()
            .cloned()
            .map(Into::into)
            .collect(),
    })
}

fn map_attendee(value: GoogleAttendee) -> Option<CalendarAttendee> {
    let email = value.email?.to_ascii_lowercase();
    Some(CalendarAttendee {
        email,
        display_name: value.display_name,
        response_status: match value.response_status.as_deref() {
            Some("accepted") => AttendeeResponseStatus::Accepted,
            Some("declined") => AttendeeResponseStatus::Declined,
            Some("tentative") => AttendeeResponseStatus::Tentative,
            _ => AttendeeResponseStatus::NeedsAction,
        },
        is_organizer: value.organizer,
        is_optional: value.optional,
        is_self: value.is_self,
        comment: value.comment,
    })
}

fn conference_url(data: Option<&GoogleConferenceData>) -> Option<String> {
    data.and_then(|data| {
        data.entry_points
            .iter()
            .find(|entry| entry.entry_point_type.as_deref() == Some("video"))
            .and_then(|entry| entry.uri.clone())
    })
}

/// Classify the conference behind a join URL. Only `hangoutsMeet` is one
/// Macro may rewrite; a bare `hangoutLink` with no conference data is a
/// legacy classic Hangout, which Macro also leaves alone.
fn conference_provider(
    data: Option<&GoogleConferenceData>,
    has_url: bool,
) -> Option<ConferenceProvider> {
    if !has_url {
        return None;
    }
    let solution_type = data
        .and_then(|data| data.conference_solution.as_ref())
        .and_then(|solution| solution.key.as_ref())
        .and_then(|key| key.solution_type.as_deref());
    Some(match solution_type {
        Some("hangoutsMeet") => ConferenceProvider::GoogleMeet,
        _ => ConferenceProvider::Other,
    })
}

/// Whether Google is still generating a requested conference. Creation is
/// asynchronous, so the mutation echo can carry a conference with no entry
/// points yet; callers re-read the event instead of persisting that gap.
fn conference_is_pending(data: Option<&GoogleConferenceData>) -> bool {
    data.and_then(|data| data.create_request.as_ref())
        .and_then(|request| request.status.as_ref())
        .and_then(|status| status.status_code.as_deref())
        == Some("pending")
}

fn google_status(value: Option<&str>) -> EventStatus {
    match value {
        Some("tentative") => EventStatus::Tentative,
        Some("cancelled") => EventStatus::Cancelled,
        _ => EventStatus::Confirmed,
    }
}

fn google_visibility(value: Option<&str>) -> EventVisibility {
    match value {
        Some("public") => EventVisibility::Public,
        Some("private") => EventVisibility::Private,
        Some("confidential") => EventVisibility::Confidential,
        _ => EventVisibility::Default,
    }
}

/// Unknown provider types fall back to `default` so a new Google event type
/// never breaks ingestion.
fn google_event_type(value: Option<&str>) -> EventType {
    match value {
        Some("outOfOffice") => EventType::OutOfOffice,
        Some("focusTime") => EventType::FocusTime,
        Some("workingLocation") => EventType::WorkingLocation,
        Some("birthday") => EventType::Birthday,
        Some("fromGmail") => EventType::FromGmail,
        _ => EventType::Default,
    }
}

fn google_transparency(value: Option<&str>) -> EventTransparency {
    if value == Some("transparent") {
        EventTransparency::Transparent
    } else {
        EventTransparency::Opaque
    }
}

fn parse_datetime(value: Option<&str>) -> Option<DateTime<Utc>> {
    value
        .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
        .map(|value| value.with_timezone(&Utc))
}

fn report(error: impl std::error::Error + Send + Sync + 'static) -> Report {
    rootcause::report!(error).into()
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleChannelResponse {
    resource_id: String,
    expiration: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleCalendarListResponse {
    #[serde(default)]
    items: Vec<GoogleCalendar>,
    next_page_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GoogleErrorResponse {
    error: GoogleErrorBody,
}

#[derive(Debug, Deserialize)]
struct GoogleErrorBody {
    message: String,
    #[serde(default)]
    errors: Vec<GoogleErrorDetail>,
}

#[derive(Debug, Deserialize)]
struct GoogleErrorDetail {
    reason: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleCalendar {
    id: String,
    summary: String,
    description: Option<String>,
    time_zone: Option<String>,
    background_color: Option<String>,
    access_role: Option<String>,
    #[serde(default)]
    primary: bool,
    #[serde(default)]
    selected: bool,
    #[serde(default)]
    default_reminders: Vec<GoogleReminderOverride>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleEventListResponse {
    #[serde(default)]
    items: Vec<GoogleEvent>,
    next_page_token: Option<String>,
    next_sync_token: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct GoogleEvent {
    id: String,
    #[serde(rename = "iCalUID")]
    #[serde(default)]
    ical_uid: String,
    etag: Option<String>,
    status: Option<String>,
    summary: Option<String>,
    description: Option<String>,
    location: Option<String>,
    visibility: Option<String>,
    transparency: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    color_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    event_type: Option<String>,
    start: Option<GoogleEventDateTime>,
    end: Option<GoogleEventDateTime>,
    #[serde(default)]
    recurrence: Vec<String>,
    recurring_event_id: Option<String>,
    original_start_time: Option<GoogleEventDateTime>,
    organizer: Option<GooglePerson>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    creator: Option<GooglePerson>,
    #[serde(default)]
    attendees: Option<Vec<GoogleAttendee>>,
    hangout_link: Option<String>,
    conference_data: Option<GoogleConferenceData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reminders: Option<GoogleEventReminders>,
    /// Signed, as Google stores it: an event imported from another calendar
    /// keeps that calendar's iCalendar SEQUENCE, which can be negative.
    /// [`google_sequence`] maps it.
    sequence: Option<i64>,
    created: Option<String>,
    updated: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    guests_can_modify: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    guests_can_invite_others: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    guests_can_see_other_guests: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    extended_properties: Option<GoogleExtendedProperties>,
    /// Every field Macro does not map, so the stored raw payload is Google's
    /// event as it arrived.
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

/// Macro's revision number for Google's `sequence`: a negative one, which
/// only an imported event carries, reads as 0, and one past `u32` as the
/// largest, so one event's odd value can't fail its calendar's whole sync.
fn google_sequence(google: i64) -> u32 {
    u32::try_from(google.max(0)).unwrap_or(u32::MAX)
}

/// Key-value pairs an app stores on an event. `private` ones belong to the
/// one calendar's copy they were written to; `shared` ones reach every copy.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct GoogleExtendedProperties {
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    private: serde_json::Map<String, serde_json::Value>,
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

/// The requester's private reminder configuration on an event.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct GoogleEventReminders {
    #[serde(default)]
    use_default: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    overrides: Vec<GoogleReminderOverride>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct GoogleReminderOverride {
    method: String,
    minutes: u32,
}

impl From<GoogleReminderOverride> for EventReminderOverride {
    fn from(value: GoogleReminderOverride) -> Self {
        Self {
            method: value.method,
            minutes: value.minutes,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct GoogleEventDateTime {
    date: Option<String>,
    date_time: Option<String>,
    time_zone: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct GooglePerson {
    email: Option<String>,
    display_name: Option<String>,
}

/// Writes replace the whole `attendees` array, so every field Google returns
/// must survive a deserialize/serialize round trip; unmapped fields (id,
/// additionalGuests, resource, ...) are carried through `extra`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct GoogleAttendee {
    #[serde(skip_serializing_if = "Option::is_none")]
    email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_status: Option<String>,
    #[serde(default)]
    organizer: bool,
    #[serde(default)]
    optional: bool,
    #[serde(default, rename = "self")]
    is_self: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    comment: Option<String>,
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct GoogleConferenceData {
    #[serde(default)]
    entry_points: Vec<GoogleEntryPoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    conference_solution: Option<GoogleConferenceSolution>,
    #[serde(skip_serializing_if = "Option::is_none")]
    create_request: Option<GoogleConferenceCreateRequest>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct GoogleConferenceSolution {
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<GoogleConferenceSolutionKey>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct GoogleConferenceSolutionKey {
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    solution_type: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct GoogleConferenceCreateRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<GoogleConferenceCreateStatus>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct GoogleConferenceCreateStatus {
    #[serde(skip_serializing_if = "Option::is_none")]
    status_code: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct GoogleEntryPoint {
    entry_point_type: Option<String>,
    uri: Option<String>,
}

#[cfg(test)]
mod test;
