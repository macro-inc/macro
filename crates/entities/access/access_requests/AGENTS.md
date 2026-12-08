# Access requests

Initial access requests and upgrades, owner review, and direct user grants.
Document storage mounts the HTTP adapter and runs the durable dispatcher. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Boundaries

- Authorization and workflow policy stay in `core/src/service.rs`. The
  database adapter reads ownership facts and applies grants through
  `entity_access_db_utils`.
- Asking for initial access cannot require an existing View receipt. Request
  state hides owner details and other people's requests from callers without
  access; recorded reviewers can review without a separate View grant.
- Request state reports Owner for the recorded user owner of a document, chat,
  or folder, whatever that owner's grant row says, because those entities' read
  extractors do the same. The web app compares the two levels and reloads on a
  mismatch.

## Checks

- `cargo test -p access_requests_core -p access_requests_inbound -p access_requests_outbound` with `SQLX_OFFLINE` unset and a live test
  database; regenerate root SQLx metadata after changing queries.

## Gotchas

- Every state change writes its delivery event in the same transaction. The
  latest event withdraws its immediate pending predecessor, so delayed delivery
  never resurrects an old request; keep this chain when changing retries.
- Request grants only upgrade. Explicit owner changes may lower or remove a
  direct grant while preserving inherited, channel, and team access.
- Submissions and level changes are limited to one per minute per requester and
  entity. Identical pending replays are harmless; cancellation stays available
  and keeps the deadline. Approval clears it for a further upgrade; denial
  replaces it with a 24-hour cooldown.
- `ShareEntityType::Harness` is limited to the owner's teammates, and the HTTP
  adapter rejects resolving and direct grants from anything but the owner's own
  session, so an agent can ask but never decide.
- `ShareEntityType::ExternalChat` uses the generic workflow; viewing requires
  no provider account.
