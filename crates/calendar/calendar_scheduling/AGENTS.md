# calendar_scheduling

Personal and Macro-team booking pages: event types, availability,
collective/round-robin hosts, booking limits and the booking lifecycle.
[README](README.md) has product semantics, required migrations and web routes.
The `CalendarEvent` entity and sync are `crates/calendar/calendar_events`.
`calendar_service` mounts it at `/scheduling`; host routes in
`inbound/src/router.rs` are listed in `calendar_service/src/api/swagger.rs`
(keep `ToSchema` beside `JsonSchema`). Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p calendar_scheduling_core -p calendar_scheduling_inbound -p calendar_scheduling_outbound` (`SQLX_OFFLINE` unset).

## Gotchas

- Replacement availability uses visitor `timeZone` and local date; omitted zones
  and host admin keep schedule-date semantics.
- Booking range queries are half-open and capped at 733 days / 5,000 records;
  insights treat query failures as errors, never empty datasets.
- The authorized booking list includes the optional source form row for
  correlation. Guest receipts omit it and the retry key stays private.
- Bookings keep their original event/schedule snapshot after edits or link
  removal: never resolve them through live link config. Reschedule counts
  increment only after a successful move.
- "Manage this booking" follows the record's `language`. Reschedules read stored
  details (`CalendarEventDetailsReader`) and patch description and time in one
  update; a second update sends a duplicate invitation.
- Availability, reschedule slots, booking tools and form bookings gate on
  `macro_services/sync_health.rs`: only Busy calendars count, transient failures
  serve stored events for `STALE_AVAILABILITY_WINDOW` after the next due sync,
  and creation refuses only permanent/reauth failures. Change them together.
- `Service::save` needs a booking account (primary writable calendar on a
  connected inbox) to create a personal profile; saved profiles keep saving if
  calendars vanish; team profiles are not gated.
- A personal link's `emailLinkId` pins its inbox: creation, availability and
  form attachment need that inbox's primary calendar, with no fallback, and
  booker-facing responses drop `hosts` so hidden addresses stay private.
- Blank or legacy `"My calendar"` page names are stored as unset
  (`Service::named` resolves the name on read); never store a default name.
