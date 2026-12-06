# contacts_service

Role model for `pattern-config`; keep it exemplary, change the skill when you change the shape.

Composition root for `crates/comms/contacts`: HTTP router, an SQS worker ingesting
connection events, and an outbox worker notifying `connection_gateway`. Routes,
queries and domain logic live in the crate.

## Gotchas

- The router reads through `FlaggedContactReads`: `GET /contacts` and
  `GET /contacts/search` follow each caller's `contacts-list-reads` flag, while
  `GET /contacts/lists/{list}/members` reads the list-aware tables for every
  caller; the workers write through the domain service directly.
- `POSTHOG_API_KEY`/`POSTHOG_HOST` are optional: unset or blank, every caller
  reads the legacy graph; a flag load waits at most 300 ms.
- `src/bin/contacts_backfill.rs` backfills contact lists and audits the legacy
  graph; run order is in `README.md`. Never run it against dev or prod without
  approval.
- `README.md` and the `just` recipes describe a `connections` table and a
  `my-test-queue` workflow predating the outbox design: a local-SQS smoke test,
  not the current schema.
- The HTTP boundary validates optional signed agent correlation without
  changing existing authorization.
