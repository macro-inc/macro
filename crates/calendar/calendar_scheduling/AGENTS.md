# calendar_scheduling

## What it is

Part of Calendar: personal and Macro-team booking pages — event types,
availability, collective/round-robin hosts, booking limits, and the booking
lifecycle. See `README.md` for the full product model and the required
MacroDB migrations.

## Start here

- `README.md`: integration requirements, booking semantics, and web entry points
  (`/app/book/:profile/:slug?`, `/app/booking/:id#token`) — read before changing behavior.
- `core/src/service.rs`: authorization and booking policy (the crate's core).
- `core/src/booking_links.rs` + `core/src/booking_link_models.rs`: event-type
  and booking-link models.
- `core/src/availability.rs`: weekly schedules, date overrides, and conflict
  resolution across connected calendars.
- `outbound/src/postgres.rs`: storage (feature `postgres`).
- `outbound/src/macro_services.rs`, `outbound/src/meeting_links.rs`: calendar/team
  domain ports and Macro-call meeting links (feature `calendar`).

## Scope

- Owns: booking links, event types, availability computation, and the booking/
  cancellation/reschedule lifecycle.
- Not here: the underlying `CalendarEvent` entity, sync, or team sharing →
  `crates/calendar/calendar_events`.

## Boundaries

- Depends on: `calendar_events`, `teams`, `email_validator`, `model_user` (the
  interface `Language`); optionally `call` via `calendar_events` (meeting links).
- Used by: `forms`, `agent_tools`, `calendar_service` (router, mounted at `/scheduling`).

## Interfaces

- Host routes in `inbound/src/router.rs` carry `utoipa::path` annotations and are
  listed in `services/calendar_service/src/api/swagger.rs`; the SDK's
  `macro.calendar.booking` wraps them. The HTTP adapter enables the core's
  `schema` feature for these routes. Keep `ToSchema` beside every `JsonSchema`.

## Recipes

- Add a booking policy rule: `core/src/service.rs` → `core/src/booking_links.rs`
  → `outbound/src/postgres.rs` → `inbound/src/router.rs` / `inbound/src/toolset.rs`.
- Change availability computation: `core/src/availability.rs` → its callers in
  `core/src/service.rs`.

## Checks

- `cargo test -p calendar_scheduling_core -p calendar_scheduling_inbound -p calendar_scheduling_outbound` (`SQLX_OFFLINE` unset).

## Gotchas

- Replacement availability uses the visitor's `timeZone` and local date; omitted zones and host administration keep schedule-date semantics.
- Booking range queries are half-open and capped at 733 days and 5,000 records;
  insights must treat a failed query as an error, never as an empty dataset.
- Existing bookings keep their original event/schedule snapshot after the
  booking link is edited or removed — don't resolve bookings through the live
  link config.
- Reschedule counts only increase after a successful move; old records default
  to zero rather than reconstructing unknown history.
- The calendar event's "Manage this booking" line follows the record's
  `language` (`macro_services/manage_link.rs`, one label per interface
  language). A reschedule reads the event's stored details
  (`CalendarEventDetailsReader`) and patches the relabeled description with
  the new time in one update; a second update would send the guest a second
  updated invitation.
- Availability, reschedule slots, the agent's booking tools, forms bookings and
  form attachment all gate on `macro_services/sync_health.rs`: only calendars
  with Busy on count, a transient failure serves stored events for
  `STALE_AVAILABILITY_WINDOW` after the next sync was due (the last good sync,
  or a day after it for a calendar synced daily: Google's system calendars and
  an Outlook mailbox's own read-only ones), and the creation calendar refuses
  only a permanent or reauthorization failure. Change them together.
- `Service::save` refuses to create a personal profile until its owner has a
  booking account (a primary, writable calendar on a connected inbox): a page
  without one can't read availability or book. A saved profile keeps saving
  after its calendars are gone; team profiles are not gated.
- A personal link's `emailLinkId` pins the inbox its bookings land on: the
  creation calendar, availability and form attachment all require that
  inbox's primary calendar and never fall back to another, so the booker
  never sees the primary address the owner chose to hide. Booker-facing
  responses drop `hosts` for the same reason.
- A page name that is blank, or exactly the old default "My calendar", is
  unset: `Service::named` gives every read (settings, public page) the team's
  or owner's name instead, or none when that lookup fails. `Service::save`
  stores a name equal to that one as unset, because every client sends the
  filled-in name back (editor, booking-link edits, default-link creation).
  Never store a default name; it would show untranslated to every visitor and
  miss later renames.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`
