# calendar_events

The `CalendarEvent` entity, its Google, Outlook and invitation sources,
occurrences, mutations, reminders and team availability. Scheduling lives in
`crates/calendar/calendar_scheduling`; the sync outbox in `services/calendar_service`. Layers: `core`, `inbound`, `outbound`. Role model for `pattern-queues`; keep it exemplary, change the skill when you change the shape.

## Checks

- `cargo test -p 'calendar_events_*'` (live DB, `SQLX_OFFLINE` unset);
  `cargo test -p gmail_emulator calendar` when calling Google in a new way.

## Gotchas

- Each connected inbox holds its own copy of a meeting; copies pair by SQL
  `calendar_meeting_uid(ical_uid)` (unwraps Exchange's `vCal-Uid`), never the
  raw UID. Recurrence instances are occurrences, not entities.
- Occurrence reads reject windows outside the materialized range
  (`OccurrenceRange::historical_sync`).
- Guests never replace attendees: use `invite_guests`. Organizer-only changes
  write the organizer's copy (`mutations/organizer_copy.rs`), whose guest policy
  every Macro-held copy mirrors (`outbound/pg/guest_policy.rs`).
- `viewer_can` is viewer-relative: resolve it per read, never store it. Caches
  refetch only what the change log lists, so a capability or label-resolution
  change ships a migration logging every affected row, merged only after the
  reading release is live (migrations run before services roll).
- Anything a client must see (error badge, color, discovery marks) needs an
  `UpsertCalendar`/event change-log entry; a refresh nudge alone is not enough.
- Agents never pick between a user's inboxes: `check_copy` answers 409
  `copy_choice_required`; create refuses agent runs (403
  `confirmation_required`).
- `domain::labels` alone decides "whose calendar / my role"; every
  `calendar_availability_preferences` reader defaults `COALESCE(..., true)`.
- A person's zone is `CalendarOccurrenceService::time_zone`, not `calendars.time_zone`.
- A channel-shared event imports as a capability-free snapshot
  (`mutations/copy.rs`); never import over a UID the calendar holds.
- Custom colors live in `calendar_color_preferences` (sync overwrites `calendars.color`).
- `upsert_event` strips U+0000 first: one failing Outlook event blocks its
  calendar. Unreadable Outlook events are skipped, not errors.
- A gate refusal (`CalendarProviderErrorKind::Deferred`) is not a failure:
  release the lease, record no attempt or badge.
- Re-arming a `calendar_sync_outbox` row must set `armed_at` and `routine`.
- `claim_outlook_calendar` runs every poll: index probes only, and pre-filter
  `ON CONFLICT DO UPDATE ... WHERE` (it locks rows even when false).
- The OOO overlay filters on the typed `event_type` index, never the payload.
- Google single-occurrence writes (`instance_id_at`) fall back from the 1-day
  `events.instances` window to the series' live `iCalUID` exception (`instance_lookup`).
- Hosts send `gateway_refresh` notifiers from their `event_broker_tracker`.

[Team sharing](../../../docs/design/calendar-team-sharing.md),
`docs/design/calendar-scheduling-v1.md`
