//! Reuses calendar writes, sync projections, and current team membership.
use calendar_events_core::ports::CalendarEventDetailsReader;
use calendar_events_core::ports::CalendarUpdateScope;
use calendar_scheduling_core::{
    availability::day_start,
    booking_link_models::BookingAccount,
    models::*,
    ports::{BookingAccounts, Calendars, Directory},
};
use chrono::{DateTime, Duration, Utc};
use chrono_tz::Tz;
use manage_link::{manage_line, manage_url, relabel};
use std::collections::HashMap;
use std::sync::Arc;
use sync_health::HostCalendars;
use teams_core::model::TeamError;
use uuid::Uuid;
use {
    calendar_events_core::labels::CalendarLabels, calendar_events_core::labels::attends_meeting,
    calendar_events_core::meeting_links::MacroCallEventError,
    calendar_events_core::meeting_links::create_event_with_macro_call,
    calendar_events_core::meeting_links::first_macro_call_url,
    calendar_events_core::models::CalendarAttendee,
    calendar_events_core::models::CalendarAttendeeInput,
    calendar_events_core::models::CalendarEvent, calendar_events_core::models::CalendarEventDraft,
    calendar_events_core::models::ConferenceChange, calendar_events_core::models::EventTime,
    calendar_events_core::models::EventTransparency, calendar_events_core::models::OccurrenceRange,
    calendar_events_core::models::VisibleCalendar,
    calendar_events_core::ports::CalendarCreationRecoveryService,
    calendar_events_core::ports::CalendarDeletionScope,
    calendar_events_core::ports::CalendarEventLabelReader,
    calendar_events_core::ports::CalendarMutationError,
    calendar_events_core::ports::CalendarOccurrenceService,
    calendar_events_core::ports::CalendarSyncHealthReader,
    calendar_events_core::ports::MeetingLinkProvider,
    calendar_events_core::ports::UnavailableMeetingLinks,
};
use {teams_core::model::TeamRole, teams_core::team_repo::TeamRepository};

/// Adapter composed from existing domain services, never their outbound implementations.
pub struct MacroCalendars<O, M, L = UnavailableMeetingLinks> {
    occurrences: Arc<O>,
    mutations: Arc<M>,
    meeting_links: Arc<L>,
    management_origin: Option<String>,
}
impl<O, M> MacroCalendars<O, M, UnavailableMeetingLinks> {
    /// Wire the host's calendar domain capabilities without Macro call creation.
    pub fn new(occurrences: Arc<O>, mutations: Arc<M>, management_origin: Option<String>) -> Self {
        Self::with_meeting_links(
            occurrences,
            mutations,
            Arc::new(UnavailableMeetingLinks),
            management_origin,
        )
    }
}
impl<O, M, L> MacroCalendars<O, M, L> {
    /// Wire calendar capabilities and the meeting service that mints Macro calls.
    pub fn with_meeting_links(
        occurrences: Arc<O>,
        mutations: Arc<M>,
        meeting_links: Arc<L>,
        management_origin: Option<String>,
    ) -> Self {
        Self {
            occurrences,
            mutations,
            meeting_links,
            management_origin,
        }
    }
}
impl<O: CalendarSyncHealthReader, M, L> MacroCalendars<O, M, L> {
    /// Check that `calendars`, the host's, are current enough to offer their
    /// free time, and that one can take the booking (`inbox`'s, when the link
    /// books on a chosen connected inbox).
    async fn check_availability(
        &self,
        host: &str,
        calendars: &[VisibleCalendar],
        inbox: Option<Uuid>,
    ) -> Result<sync_health::Served, Error> {
        let health = self
            .occurrences
            .calendar_sync_health(host)
            .await
            .map_err(|_| Error::CalendarUnavailable)?;
        HostCalendars {
            calendars,
            health: &health,
        }
        .check_availability(Utc::now(), inbox)
        .map_err(|refusal| {
            let span = tracing::Span::current();
            span.record("outcome", "refused");
            span.record("reason", refusal.as_str());
            Error::CalendarUnavailable
        })
    }
}
impl<O, M, L> MacroCalendars<O, M, L>
where
    O: CalendarOccurrenceService,
    M: CalendarCreationRecoveryService,
    L: MeetingLinkProvider,
{
    async fn create_macro_call(
        &self,
        organizer: &str,
        calendar_id: Option<Uuid>,
        draft: CalendarEventDraft,
    ) -> Result<(Uuid, String), Error> {
        let created = create_event_with_macro_call(
            &*self.mutations,
            &*self.meeting_links,
            organizer,
            None,
            calendar_id,
            draft,
        )
        .await
        .map_err(|error| {
            tracing::error!(error = ?error, "scheduling macro call creation failed");
            match &error {
                MacroCallEventError::Calendar(error) => calendar_failure(error),
                MacroCallEventError::MeetingLink(_) => Error::CalendarUnavailable,
            }
        })?;
        let minted = created.meeting_link.url;
        if carries_url(
            created.event.location.as_deref(),
            created.event.description.as_deref(),
            &minted,
        ) {
            return Ok((created.event.id, minted));
        }
        // An idempotent replay returned the event written earlier. Drop the
        // meeting minted for this attempt and keep the link already on it.
        if let Err(error) = self
            .meeting_links
            .cancel_meeting_link(organizer, created.meeting_link.id)
            .await
        {
            tracing::warn!(
                error = ?error,
                meeting_id = %created.meeting_link.id,
                "failed to cancel a macro call minted for an existing booking event"
            );
        }
        let url = first_macro_call_url(
            created.event.location.as_deref(),
            created.event.description.as_deref(),
        )
        .or(created.event.conference_url)
        .or(created.event.location)
        .unwrap_or_default();
        Ok((created.event.id, url))
    }
}
impl<O, M: CalendarEventDetailsReader, L> MacroCalendars<O, M, L> {
    /// The event's description with its management line relabeled in the
    /// booking's language, or `None` to leave the description as it is. The
    /// line only helps the guest, so a failed read moves the booking without
    /// touching it.
    async fn relabeled_description(
        &self,
        host: &str,
        event_id: Uuid,
        record: &BookingRecord,
    ) -> Option<String> {
        let language = record.language?;
        let url = manage_url(
            self.management_origin.as_deref()?,
            record.booking.id,
            record.token,
        );
        let stored = self
            .mutations
            .details_for_update(host, event_id, None, &CalendarUpdateScope::All)
            .await
            .inspect_err(|error| {
                tracing::warn!(error = ?error, "failed to read a booking's calendar event description");
            })
            .ok()?;
        relabel(stored.description.as_deref()?, &url, language)
    }
}
impl<O: CalendarOccurrenceService, M, L> MacroCalendars<O, M, L> {
    /// The zone a host's days run in, `None` when it is unknown or cannot be
    /// read: their all-day events then cover the day at every offset, which
    /// never offers time they could be away.
    async fn host_zone(&self, host: &str) -> Option<Tz> {
        match self.occurrences.time_zone(host).await {
            Ok(zone) => zone.map(|resolved| resolved.time_zone),
            Err(error) => {
                tracing::warn!(error = ?error, "host time zone unavailable for all-day busy time");
                None
            }
        }
    }
}
impl<O, M, L> Calendars for MacroCalendars<O, M, L>
where
    O: CalendarOccurrenceService + CalendarSyncHealthReader + CalendarEventLabelReader,
    M: CalendarCreationRecoveryService + CalendarEventDetailsReader,
    L: MeetingLinkProvider,
{
    #[tracing::instrument(
        name = "scheduling.creation_calendar",
        skip_all,
        fields(
            email_link_id = tracing::field::Empty,
            calendar_id = tracing::field::Empty,
            outcome = tracing::field::Empty,
        ),
        err(level = tracing::Level::DEBUG)
    )]
    async fn creation_calendar(&self, host: &str, inbox: Option<Uuid>) -> Result<Uuid, Error> {
        let calendars = self
            .mutations
            .list_visible_calendars(host)
            .await
            .map_err(|_| Error::CalendarUnavailable)?;
        let health = self
            .occurrences
            .calendar_sync_health(host)
            .await
            .map_err(|_| Error::CalendarUnavailable)?;
        let host_calendars = HostCalendars {
            calendars: &calendars,
            health: &health,
        };
        let span = tracing::Span::current();
        let Some(calendar) = calendars
            .iter()
            .find(|c| host_calendars.can_take_bookings(c, inbox))
        else {
            span.record("outcome", "refused");
            return Err(Error::CalendarUnavailable);
        };
        span.record(
            "email_link_id",
            tracing::field::display(calendar.email_link_id),
        );
        span.record("calendar_id", tracing::field::display(calendar.id));
        span.record("outcome", "chosen");
        Ok(calendar.id)
    }
    #[tracing::instrument(
        name = "scheduling.busy_time",
        skip_all,
        fields(
            host_count = hosts.len(),
            outcome = tracing::field::Empty,
            reason = tracing::field::Empty,
            all_day_every_offset = tracing::field::Empty,
        ),
        err(level = tracing::Level::DEBUG)
    )]
    async fn busy(
        &self,
        hosts: &[String],
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        exclude_event: Option<Uuid>,
        inbox: Option<Uuid>,
    ) -> Result<Vec<BusyRange>, Error> {
        let mut events = vec![];
        let mut served = sync_health::Served::Current;
        for host in hosts {
            // Read in process, never through the calendar service's HTTP
            // listing: a host on an older build would answer with an older
            // default for the availability setting and free busy time.
            let calendars = self
                .occurrences
                .list_visible_calendars(host)
                .await
                .map_err(|_| Error::CalendarUnavailable)?;
            if self.check_availability(host, &calendars, inbox).await?
                == sync_health::Served::WithinWindow
            {
                served = sync_health::Served::WithinWindow;
            }
            let range = OccurrenceRange {
                starts_at: start,
                ends_at: end,
                start_date: (start - Duration::days(1)).date_naive(),
                end_date: (end + Duration::days(2)).date_naive(),
            };
            let rows = self
                .occurrences
                .list_occurrences(host, range, None, 2001)
                .await
                .map_err(|_| Error::CalendarUnavailable)?;
            // Never treat a truncated occurrence result as free time.
            if rows.len() > 2000 {
                return Err(Error::CalendarUnavailable);
            }
            let own_addresses = self
                .occurrences
                .own_organizers(host)
                .await
                .map_err(|_| Error::CalendarUnavailable)?
                .addresses;
            let schedule = Arc::new(HostSchedule {
                labels: CalendarLabels::from_calendars(calendars),
                own_addresses,
            });
            events.extend(rows.into_iter().map(|listing| {
                let (event, occurrence) = listing.into_occurrence_event();
                (host.clone(), schedule.clone(), event, occurrence)
            }));
        }
        tracing::Span::current().record("outcome", served.as_str());
        let excluded_uid = events
            .iter()
            .find(|(_, _, event, _)| Some(event.id) == exclude_event)
            .map(|(_, _, event, _)| event.ical_uid.clone());
        let mut busy = vec![];
        let mut zones: HashMap<String, Option<Tz>> = HashMap::new();
        let mut every_offset = 0;
        for (host, schedule, event, occurrence) in events {
            let declined = {
                let mut owned = event
                    .attendees
                    .iter()
                    .filter(|a| schedule.is_own(a))
                    .peekable();
                owned.peek().is_some()
                    && owned.all(|a| {
                        a.response_status
                            == calendar_events_core::models::AttendeeResponseStatus::Declined
                    })
            };
            if occurrence.is_cancelled
                || Some(event.id) == exclude_event
                || excluded_uid
                    .as_ref()
                    .is_some_and(|uid| !uid.is_empty() && *uid == event.ical_uid)
                || event.transparency == EventTransparency::Transparent
                || declined
                || !schedule.occupies_host(&event)
            {
                continue;
            }
            if !occurrence.time.is_valid() {
                return Err(Error::CalendarUnavailable);
            }
            if !occurrence.time.has_positive_duration() {
                continue;
            }
            let (start, end) = match occurrence.time {
                EventTime::Timed {
                    starts_at, ends_at, ..
                } => (starts_at, ends_at),
                EventTime::AllDay {
                    start_date,
                    end_date,
                } => {
                    let zone = match zones.get(&host) {
                        Some(zone) => *zone,
                        None => {
                            let zone = self.host_zone(&host).await;
                            zones.insert(host.clone(), zone);
                            zone
                        }
                    };
                    match zone.and_then(|zone| {
                        Some((day_start(start_date, zone)?, day_start(end_date, zone)?))
                    }) {
                        Some(days) => days,
                        // All-day dates without the host's zone conservatively cover
                        // every UTC offset.
                        None => {
                            every_offset += 1;
                            (
                                start_date
                                    .and_hms_opt(0, 0, 0)
                                    .ok_or(Error::CalendarUnavailable)?
                                    .and_utc()
                                    - Duration::hours(14),
                                end_date
                                    .and_hms_opt(0, 0, 0)
                                    .ok_or(Error::CalendarUnavailable)?
                                    .and_utc()
                                    + Duration::hours(12),
                            )
                        }
                    }
                }
            };
            busy.push(BusyRange { host, start, end });
        }
        tracing::Span::current().record("all_day_every_offset", every_offset);
        Ok(busy)
    }
    async fn create(
        &self,
        record: &BookingRecord,
        event: &EventType,
    ) -> Result<(Uuid, String), Error> {
        let organizer = record
            .booking
            .hosts
            .first()
            .ok_or(Error::CalendarRejected)?;
        let mut emails = vec![record.booking.email.clone()];
        for host in record.booking.hosts.iter().skip(1) {
            let user: macro_user_id::user_id::MacroUserIdStr<'_> = host
                .as_str()
                .try_into()
                .map_err(|_| Error::CalendarRejected)?;
            emails.push(user.email_part().as_ref().to_owned());
        }
        let answers = event
            .questions
            .iter()
            .filter_map(|q| {
                record
                    .booking
                    .answers
                    .get(&q.id)
                    .map(|a| format!("{}: {}", q.label, a))
            })
            .collect::<Vec<_>>()
            .join("\n");
        let management = self
            .management_origin
            .as_ref()
            .map(|origin| {
                let url = manage_url(origin, record.booking.id, record.token);
                format!("\n\n{}", manage_line(record.language, &url))
            })
            .unwrap_or_default();
        let draft = CalendarEventDraft {
            idempotency_key: Some(record.booking.id),
            title: format!("{} — {}", record.booking.title, record.booking.name),
            description: Some(format!(
                "{}\n\n{}{}",
                event.description, answers, management
            )),
            location: (!event.location.is_empty()).then(|| event.location.clone()),
            time: EventTime::Timed {
                starts_at: record.booking.starts_at,
                ends_at: record.booking.ends_at,
                time_zone: Some(record.booking.time_zone.to_string()),
            },
            attendees: emails
                .into_iter()
                .map(|email| CalendarAttendeeInput {
                    email,
                    is_optional: false,
                    response_status: None,
                })
                .collect(),
            recurrence_lines: vec![],
            visibility: None,
            transparency: None,
            reminders: None,
            conference: (!event.macro_call && event.google_meet)
                .then_some(ConferenceChange::ProviderDefault),
            out_of_office: None,
            guest_policy: None,
        };
        if event.macro_call {
            if event.google_meet {
                tracing::error!("booking link requested both a Macro call and Google Meet");
                return Err(Error::CalendarRejected);
            }
            return self
                .create_macro_call(organizer, record.calendar_id, draft)
                .await;
        }
        let result = self
            .mutations
            .create_event(organizer, None, record.calendar_id, draft)
            .await
            .map_err(|error| {
                tracing::error!(error=?error,"scheduling calendar creation failed");
                calendar_failure(&error)
            })?;
        if event.google_meet
            && result
                .conference_url
                .as_ref()
                .is_none_or(|url| url.is_empty())
        {
            return Err(Error::CalendarUnavailable);
        }
        Ok((
            result.id,
            result
                .conference_url
                .or(result.location)
                .unwrap_or_default(),
        ))
    }
    async fn cancel(&self, record: &BookingRecord) -> Result<(), Error> {
        if let Some(calendar_id) = record.calendar_id {
            return self
                .mutations
                .delete_created_event(
                    record
                        .booking
                        .hosts
                        .first()
                        .ok_or(Error::CalendarUnavailable)?,
                    calendar_id,
                    record.booking.id,
                )
                .await
                .map_err(|error| calendar_failure(&error));
        }
        if let Some(id) = record.calendar_event_id {
            self.mutations
                .delete_event(
                    record
                        .booking
                        .hosts
                        .first()
                        .ok_or(Error::CalendarUnavailable)?,
                    id,
                    None,
                    CalendarDeletionScope::All,
                )
                .await
                .map_err(|error| calendar_failure(&error))?;
        }
        Ok(())
    }
    async fn reschedule(&self, record: &BookingRecord) -> Result<(), Error> {
        if let Some(id) = record.calendar_event_id {
            let host = record
                .booking
                .hosts
                .first()
                .ok_or(Error::CalendarUnavailable)?;
            let description = self.relabeled_description(host, id, record).await;
            self.mutations
                .update_event(
                    host,
                    id,
                    None,
                    calendar_events_core::models::CalendarEventPatch {
                        time: Some(EventTime::Timed {
                            starts_at: record.booking.starts_at,
                            ends_at: record.booking.ends_at,
                            time_zone: Some(record.booking.time_zone.to_string()),
                        }),
                        description,
                        ..Default::default()
                    },
                    CalendarUpdateScope::All,
                )
                .await
                .map_err(|error| calendar_failure(&error))?;
        }
        Ok(())
    }
}
/// Whether a booking's calendar write can still succeed on a later attempt.
/// A refusal decided before anything reaches the provider, which the same
/// request will meet again, ends recovery. `ProviderRejected` is retried:
/// it also reports a write that landed but whose read-back failed, which the
/// keyed retry finds.
fn calendar_failure(error: &CalendarMutationError) -> Error {
    match error {
        CalendarMutationError::Retryable(_)
        | CalendarMutationError::PersistFailed(_)
        | CalendarMutationError::ReauthRequired(_)
        | CalendarMutationError::ProviderRejected(_) => Error::CalendarUnavailable,
        CalendarMutationError::NotFound
        | CalendarMutationError::OccurrenceNotFound
        | CalendarMutationError::ReadOnly
        | CalendarMutationError::NoWritableCalendar
        | CalendarMutationError::NotAttendee
        | CalendarMutationError::NotOrganizer
        | CalendarMutationError::GuestsCannotInvite
        | CalendarMutationError::GuestListHidden
        | CalendarMutationError::GuestsCannotModify
        | CalendarMutationError::AlreadyOnCalendar
        | CalendarMutationError::JoinRequestOpen
        | CalendarMutationError::CopyRefused(_)
        | CalendarMutationError::Snapshot
        | CalendarMutationError::InvalidInput(_) => Error::CalendarRejected,
    }
}
/// Membership adapter over the owning teams repository port.
pub struct MacroDirectory<T>(pub T);
impl<T: TeamRepository<stripe_sdk_types::StripeSdk>> Directory for MacroDirectory<T> {
    async fn user_teams(&self, user: &str) -> Result<Vec<Uuid>, Error> {
        let user = user.try_into().map_err(|_| Error::Forbidden)?;
        self.0
            .get_user_teams(&user)
            .await
            .map(|teams| teams.into_iter().map(|team| *team.id()).collect())
            .map_err(|_| Error::Unavailable)
    }
    async fn members(&self, team: Uuid) -> Result<Vec<TeamMember>, Error> {
        Ok(self
            .0
            .get_all_team_members(&team)
            .await
            .map_err(|_| Error::Forbidden)?
            .into_iter()
            .map(|m| TeamMember {
                user_id: m.user_id.to_string(),
                admin: matches!(m.role, TeamRole::Owner | TeamRole::Admin),
            })
            .collect())
    }
    async fn user_name(&self, user: &str) -> Result<Option<String>, Error> {
        let user = user.try_into().map_err(|_| Error::Forbidden)?;
        self.0
            .get_user_display_name(&user)
            .await
            .map_err(|_| Error::Unavailable)
    }
    async fn team_name(&self, team: Uuid) -> Result<Option<String>, Error> {
        match self.0.get_team_name(&team).await {
            Ok(name) => Ok(Some(name)),
            Err(TeamError::TeamDoesNotExist) => Ok(None),
            Err(_) => Err(Error::Unavailable),
        }
    }
}

impl<O, M, L> calendar_scheduling_core::ports::AttachmentReadiness for MacroCalendars<O, M, L>
where
    O: CalendarSyncHealthReader,
    M: calendar_events_core::ports::CalendarMutationService,
    L: Send + Sync + 'static,
{
    #[tracing::instrument(
        name = "scheduling.attachment_readiness",
        skip_all,
        fields(
            outcome = tracing::field::Empty,
            reason = tracing::field::Empty,
        ),
        err(level = tracing::Level::DEBUG)
    )]
    async fn ready(&self, host: &str, inbox: Option<Uuid>) -> Result<(), Error> {
        let calendars = self
            .mutations
            .list_visible_calendars(host)
            .await
            .map_err(|_| Error::CalendarUnavailable)?;
        let served = self.check_availability(host, &calendars, inbox).await?;
        tracing::Span::current().record("outcome", served.as_str());
        Ok(())
    }
}

impl<O: CalendarOccurrenceService, M: Send + Sync + 'static, L: Send + Sync + 'static>
    BookingAccounts for MacroCalendars<O, M, L>
{
    async fn booking_accounts(&self, host: &str) -> Result<Vec<BookingAccount>, Error> {
        booking_accounts(&*self.occurrences, host).await
    }
}

/// The connected accounts a host's personal links can book on, for settings
/// surfaces that make no calendar writes.
pub struct MacroBookingAccounts<O>(pub Arc<O>);

impl<O: CalendarOccurrenceService> BookingAccounts for MacroBookingAccounts<O> {
    async fn booking_accounts(&self, host: &str) -> Result<Vec<BookingAccount>, Error> {
        booking_accounts(&*self.0, host).await
    }
}

/// One account per connected inbox whose primary calendar the host can
/// write, in the listing's order: the primary inbox first.
async fn booking_accounts<O: CalendarOccurrenceService>(
    occurrences: &O,
    host: &str,
) -> Result<Vec<BookingAccount>, Error> {
    let calendars = occurrences
        .list_visible_calendars(host)
        .await
        .map_err(|_| Error::CalendarUnavailable)?;
    let mut accounts: Vec<BookingAccount> = Vec::new();
    for calendar in calendars {
        if !calendar.is_primary
            || !calendar.is_writable
            || accounts
                .iter()
                .any(|account| account.email_link_id == calendar.email_link_id)
        {
            continue;
        }
        accounts.push(BookingAccount {
            email_link_id: calendar.email_link_id,
            email_address: calendar.email_address,
            video_meetings: calendar.capabilities.conference_provider.is_some(),
        });
    }
    Ok(accounts)
}

/// What decides whether one host's events take their time: the calendars
/// they can see, and the addresses of the inboxes they connected themselves.
struct HostSchedule {
    labels: CalendarLabels,
    own_addresses: Vec<String>,
}

impl HostSchedule {
    /// Whether an attendee row is the host's own. The listing marks `is_self`
    /// on the row of whichever inbox synced the copy, and an inbox another
    /// Macro user delegated to the host is the delegator's, so only the
    /// host's own addresses say that they are the one in the meeting.
    fn is_own(&self, attendee: &CalendarAttendee) -> bool {
        self.own_addresses
            .iter()
            .any(|address| address.eq_ignore_ascii_case(&attendee.email))
    }

    /// Whether an occurrence takes the host's time: a calendar holding it
    /// counts toward their availability (one such copy is enough, and a copy
    /// on a calendar the listing does not know counts, as does an event
    /// naming no calendar), or they are in the meeting, as team availability
    /// reads it.
    fn occupies_host(&self, event: &CalendarEvent) -> bool {
        let mut calendars = event
            .calendar_id
            .into_iter()
            .chain(event.sources.iter().map(|copy| copy.calendar_id))
            .peekable();
        let counted = calendars.peek().is_none()
            || calendars.any(|id| self.labels.counts_toward_availability(id) != Some(false));
        counted
            || attends_meeting(
                &event.attendees,
                event.is_read_only,
                event.is_snapshot,
                |attendee| self.is_own(attendee),
            )
    }
}

fn carries_url(location: Option<&str>, description: Option<&str>, url: &str) -> bool {
    location.is_some_and(|value| value.contains(url))
        || description.is_some_and(|value| value.contains(url))
}

mod manage_link;
mod sync_health;
#[cfg(test)]
mod test;
