# calendar_service_rpc

The calendar service's internal API as a gRPC service on
`crates/platform/http/macro_rpc`.
`proto/calendar_service/v1/internal.proto` is the wire; `convert.rs` is the one
place proto and the `api` types meet. Callers and the service see only the
`CalendarMutations` and `SchedulingAdministration` traits, the server adapter
(`server::add_services`) and `client::CalendarRpcClient`. Adding an RPC:
[Typed RPC services](../../../../docs/development/rpc.md).

## Checks

- `cargo test -p calendar_service_rpc`

## Gotchas

- A client crate may not depend on domain crates, so the calendar mutation and
  scheduling administration types here mirror `calendar_events_core`'s and
  `calendar_scheduling_core`'s: `calendar_service` and each caller convert at
  their edge. A field added there is added here too.
- Disconnecting a calendar is part of an inbox's link lifecycle served by
  `email_service`, not `calendar_service`, so there is no `DisconnectCalendar`
  RPC here.
- Callers authenticate with mTLS only: no internal key travels. `caller.rs`
  maps a certificate's `spiffe://macro.com/<env>/<service>` SAN to a
  `CallerService` and lists who may make each RPC; only
  `document-storage-service` and `agent-harness-service` are allowed.
- `CreateEvent`, `InviteGuests`, `CopySharedEvent`, `RespondToJoinRequest`,
  `UpdateEvent` with `macro_call = true` or a non-removal `ConferenceChange`,
  and `ChangeBooking` use `Idempotency::Once`.
- `macro_rpc` retries `Idempotency::Idempotent` calls on transport
  `UNAVAILABLE` without a domain code, which does not prove the service never
  received or acted on the request. Only calls safe to replay after an
  ambiguous failure use `Idempotent`: `ListVisibleCalendars`,
  `SetCalendarColor`, `UpdateEvent` (without `macro_call` or conference
  creation), `DeleteEvent`, `RespondToEvent`, `GetSettings`, `SaveSettings`,
  `ListBookingsInRange`, `GetBookingInsights`, and `ListHostReplacementSlots`.
- User ids are email addresses and events carry private meeting details: no
  span or error records either.
- Proto fields stay wire compatible: add fields with new numbers, never reuse
  one.
