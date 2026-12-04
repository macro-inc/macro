# calendar_events

## What it is

Part of Calendar: owns the stable `CalendarEvent` entity, its Google, Outlook
and email-invitation sources, recurrence occurrences, mutations, reminder
dispatch, and team availability.

## Start here

- `src/domain/models.rs`, `src/domain/events.rs`: the entity and occurrences.
- `src/domain/mutations.rs` and `src/domain/mutations/`: writes, invites,
  guest policy, organizer-copy routing, snapshot copies, join requests.
- `src/domain/capabilities.rs`, `src/domain/labels.rs`, `src/domain/copies.rs`:
  `viewerCan`, whose calendar/role an event is, and the multi-inbox copy rule.
- `src/domain/outlook.rs`, `src/outbound/pg/outlook.rs`: durable Outlook sync.
- `src/outbound/google.rs` (`GoogleCalendarApiUrl`), `src/outbound/pg.rs`.
- `src/outbound/gateway_refresh.rs` (feature `gateway-refresh`): the refresh
  notifiers every host composes; send from the host's `event_broker_tracker`.

## Scope

- Not here: booking links and scheduling → `crates/calendar_scheduling`; the
  HTTP composition root and sync outbox → `services/calendar_service`.

## Boundaries

- Optional features: `call-meetings`, `notify`, `dispatch`/`dispatch-sqs`,
  `gateway-refresh`, `ai_tools`, `outlook`.
- Used by: `email`, `ai_tools`, `graphql_calendar`, `calendar_scheduling`,
  `search_service`, `document_storage_service`.

## Checks

- `cargo test -p calendar_events` (needs a live DB; `SQLX_OFFLINE` unset).
- `cargo test -p gmail_emulator calendar` when the Google adapter calls
  Google in a new way.

## Gotchas

- Each connected inbox holds its own copy (entity) of a meeting; copies pair
  by the SQL `calendar_meeting_uid(ical_uid)` (unwraps Exchange's `vCal-Uid`),
  never the raw UID. Recurrence instances are occurrences, not entities.
- Occurrence reads reject windows outside the materialized range
  (`OccurrenceRange::historical_sync`); streamed sync plans a day inside it.
- Guests never replace attendees: they go through `invite_guests`
  (`src/domain/mutations/invite.rs`). Organizer-only changes write the
  organizer's copy (`src/domain/mutations/organizer_copy.rs`), whose guest policy every
  Macro-held copy mirrors (`src/outbound/pg/guest_policy.rs`).
- `viewer_can` is viewer-relative: resolve it per read, never store it. Caches
  refetch only what the change log lists, so a change to capability or
  calendar-label resolution ships a migration logging every affected row, merged
  only after the reading release is live (migrations run before services roll).
- Anything a client must see (sync error badge, color, discovery marks) needs an
  `UpsertCalendar`/event change-log entry; a refresh nudge alone is not enough.
- Agents must never pick between a user's inboxes: `check_copy` refuses
  ambiguous copy changes (409 `copy_choice_required`) and the create route
  refuses agent runs (403 `confirmation_required`).
- `domain::labels` is the only place "whose calendar / my role" is decided;
  every `calendar_availability_preferences` reader defaults with
  `COALESCE(..., true)`. Change them together.
- A person's zone is `CalendarOccurrenceService::time_zone`, not `calendars.time_zone`.
- A channel-shared event is imported as a snapshot
  (`src/domain/mutations/copy.rs`) granting no capability; never import over
  a UID the calendar holds. DB triggers clean up share grants and join-request
  notifications.
- Custom colors live in `calendar_color_preferences` (sync overwrites
  `calendars.color`).
- `upsert_event` strips U+0000 first (`src/outbound/pg/nul_characters.rs`):
  one failing Outlook event blocks its whole calendar. Unreadable Outlook
  events are skipped, not errors.
- A gate refusal (`CalendarProviderErrorKind::Deferred`) is not a failure:
  release the lease, record no attempt or badge.
- Re-arming a `calendar_sync_outbox` row must set `armed_at` and `routine`
  (see `services/calendar_service/AGENTS.md`).
- `claim_outlook_calendar` maintenance runs every poll: index probes only, and
  pre-filter `ON CONFLICT DO UPDATE ... WHERE` (it locks rows even when false).
- The OOO overlay (`src/outbound/pg_team/ooo.rs`) filters on the typed
  `event_type` index, never the payload's `eventType`.

## Related

- Docs: [team sharing](../../docs/design/calendar-team-sharing.md) (OOO refresh
  hint, Outlook certification), `docs/design/calendar-scheduling-v1.md`
- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`
