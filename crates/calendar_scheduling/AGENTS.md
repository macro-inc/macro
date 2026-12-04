# calendar_scheduling

## What it is

Part of Calendar: personal and Macro-team booking pages — event types,
availability, collective/round-robin hosts, booking limits, and the booking
lifecycle. See `README.md` for product semantics and required MacroDB migrations.

## Start here

- `README.md`: integration requirements, booking semantics, and web routes
  (`/app/book/:profile/:slug?`, `/app/booking/:id#token`).
- `src/domain/service.rs`: authorization and booking policy.
- `src/domain/booking_links.rs` + `src/domain/booking_link_models.rs`: event-type
  and booking-link models.
- `src/domain/availability.rs`: schedules, overrides, and conflict resolution.
- `src/outbound/postgres.rs` (`postgres` feature);
  `src/outbound/macro_services.rs`, `src/outbound/meeting_links.rs` (`calendar` feature).

## Scope & boundaries

- Owns: booking links, event types, availability, booking/cancel/reschedule lifecycle.
- Not here: `CalendarEvent` entity, sync, or team sharing → `crates/calendar_events`.
- Depends on: `calendar_events`, `teams`, `email_validator`, `model_user`
  (`Language`), optional `call` via `calendar_events`.
- Used by: `forms`, `ai_tools`, `calendar_service` (mounted at `/scheduling`;
  host routes in `src/inbound/router.rs` use `utoipa::path` in
  `calendar_service/src/api/swagger.rs`; keep `ToSchema` beside `JsonSchema`).

## Checks

- `cargo test -p calendar_scheduling` (`SQLX_OFFLINE` unset).

## Gotchas

- Replacement availability uses visitor `timeZone` and local date; omitted zones
  and host admin keep schedule-date semantics.
- Booking range queries are half-open and capped at 733 days / 5,000 records;
  insights must treat query failures as errors, never empty datasets.
- Existing bookings keep their original event/schedule snapshot after edits or
  link removal — never resolve bookings through live link config. Reschedule
  counts increment only after a successful move (old records default to zero).
- The event's "Manage this booking" line follows the record's `language`
  (`macro_services/manage_link.rs`). Reschedules read stored details
  (`CalendarEventDetailsReader`) and patch relabeled description + new time in
  one update; a second update sends a duplicate invitation.
- Availability, reschedule slots, booking tools, and form bookings gate on
  `macro_services/sync_health.rs`: only Busy calendars count, transient failures
  serve stored events for `STALE_AVAILABILITY_WINDOW` after the next due sync,
  and creation refuses only permanent/reauth failures. Change them together.
- `Service::save` requires a booking account (primary writable calendar on a
  connected inbox) to create a personal profile; saved profiles keep saving if
  calendars vanish; team profiles are not gated.
- A personal link's `emailLinkId` pins its inbox: creation, availability, and
  form attachment require that inbox's primary calendar with no fallback, and
  booker-facing responses drop `hosts` so hidden addresses stay private.
- Blank or legacy `"My calendar"` page names are stored as unset (`Service::named`
  resolves team/owner name on read); never store a default name or it shows
  untranslated and misses later renames.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`
