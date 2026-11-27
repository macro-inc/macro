# Access requests

## What it is

Owns initial access requests and upgrades, owner review, and direct user grants
for supported shared entities. Document storage mounts the HTTP adapter and runs
the durable notification/realtime dispatcher.

## Start here

- `core/src/service.rs`: reviewer authority, supported levels, cooldowns, and transitions.
- `core/src/ports.rs`: transaction and delivery contracts.
- `outbound/src/postgres.rs`: serialized writes and durable event leases.

## Boundaries

- The facade preserves `domain`, `inbound`, and `outbound` without feature
  gates. Core uses the actual `entity_access_core` ports; persistence and
  SQLx error conversion live in outbound, and HTTP errors map in inbound.

- Authorization and workflow policy stay in the domain service. The database
  adapter reads ownership facts and applies grants through `entity_access_db_utils`.
- Asking for initial access cannot require an existing View receipt. Request
  state hides owner details and other people's requests from ordinary callers
  without access; recorded reviewers can review without a separate View grant.
- Request state reports Owner for the recorded user owner of a document, chat,
  or folder, whatever that owner's grant row says, because those entities' read
  extractors do the same. The web app compares the two levels and reloads on a
  mismatch.
- Notification delivery is composed in document storage. Stable event IDs and
  durable withdrawal prevent delayed delivery from resurrecting old requests.

## Checks

- `cargo test -p access_requests_core` for workflow policy.
- `cargo test -p access_requests_inbound` for transport code.
- `cargo test -p access_requests_outbound` for the store adapter.
- `cargo test -p access_requests` runs the facade workflow integration tests
  with `SQLX_OFFLINE` unset against a verified, dedicated MacroDB instance.
- Regenerate root SQLx metadata after changing queries; see the database guide.

## Gotchas

- Every state change writes its delivery event in the same transaction. The
  latest event withdraws its immediate pending predecessor; retain this chain
  when changing retry or supersession behavior.
- Request grants only upgrade. Explicit owner changes may lower/remove a direct
  grant while preserving inherited, channel, and team access.
- Submissions and level changes are limited to one per minute for each requester
  and entity. Identical pending replays are harmless; cancellation stays available
  and preserves the deadline. Approval clears it for a further upgrade, while
  denial replaces it with the 24-hour cooldown.

- `ShareEntityType::Harness` is limited to the owner's teammates in the domain
  service, and the HTTP adapter rejects resolving and direct grants from anything
  but the owner's own session, so an agent can ask but never decide.
- `ShareEntityType::ExternalChat` uses the generic direct-access/request workflow; viewing requires no provider account.
