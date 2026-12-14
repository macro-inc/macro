# event_access

The contract every broker event implements to declare whether it leaves Macro,
to whom, and in what shape: `EventAccess` and its vocabulary (`Access`,
`Audience`, `EntityRef`, `Stage`), reached by producers through
`macro_event_broker_core::access`. Read [ACCESS_MODEL.md](ACCESS_MODEL.md) before
changing an event's access. Resolving audiences is
`crates/platform/events/event_stream/core/src/access.rs` and
`crates/integrations/webhook/core/src/ingestion.rs`. Keep this crate a leaf: never
`entity_access`, Kafka or a domain crate.

## Checks

- `just rust-test -p event_access`; changing a delivered event's access:
  `just rust-nextest --all-features -p 'event_stream_*' -p 'webhook_*'`.

## Gotchas

- Every `impl EventAccess`, with its projection and helpers, lives in its
  crate's `events.rs` (ast-grep `rust-event-access-in-events-rs`).
- `access()` matches are exhaustive with no `_ =>` arm (ast-grep
  `rust-access-no-wildcard-arm`), so a new variant must be classified.
- A public payload is an explicit projection deriving `utoipa::ToSchema`;
  routing fields go on the `Audience`, never in the payload.
- A new audience class: `Audience` here → `AudienceResolver::admits` →
  the webhook mapping → the table in ACCESS_MODEL.md.
- `event_access::AccessError` (a broken event contract) is not
  `entity_access::AccessError`; crates using both alias one.
