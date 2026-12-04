# contacts

## What it is

Part of Contacts: a hexagonal service tracking who each user knows, from
message and call activity, inboxes and explicit relationships, exposed over
HTTP and kept in sync via the connection gateway. It is mid-cutover from the
legacy graph (`contacts_connections`) to the list-aware directory
(`contact_list_members`, `contact_inbox_members`).

## Start here

- `src/domain/service.rs`, `src/domain/service/directory.rs`: use cases,
  bounded pages, search and lookups.
- `src/domain/list_reads.rs`: `FlaggedContactReads`, the per-viewer read
  cutover on PostHog `contacts-list-reads` (failed load = legacy graph).
- `src/domain/list_writes.rs`: `ListWritesGate`, the global
  `contacts-list-writes` gate on list-aware messages.
- `src/domain/models/list.rs`: `ContactList` keys (`teammates` is computed at
  read time, never stored) and `InboxSource`.
- `src/outbound/repository/directory.rs` (+ `directory/*.sql`): list-aware
  reads; `src/outbound/repository/lists.rs`: idempotent list writes.
- `src/inbound/worker.rs`: the SQS ingest worker; `src/inbound/http.rs`: HTTP.

## Scope

- Not here: CRM companies and contacts → `crates/crm`; presence and relay →
  `crates/connection_gateway_client`; the deployable → `contacts_service`.

## Boundaries

- Used by: `graphql_contacts`, `contacts_service`, `teams`, `channels`,
  `ai_tools`, `databases_sql`, `document_storage_service`,
  `authentication_service`, `email_service`, `agent_harness_service`.

## Checks

- `cargo test -p contacts --all-features -- --test-threads=2` (local MacroDB,
  `SQLX_OFFLINE` unset; see `.agents/rules/rust/guardrails.md`).
- Plan pins at 100k rows: `src/outbound/repository/directory/test/plans.rs`
  and `cargo test -p contacts --all-features '::case_lookup::' --
  --test-threads=2 --nocapture`.

## Gotchas

- Turn `contacts-list-writes` on only once every contacts worker runs a
  release that parses `DirectoryChange`; older workers delete it as
  unparseable. Legacy messages pass through ungated, and inbox writes keep
  writing the legacy edge first so the old read path stays complete.
- `src/domain/models/contact/identity-fixtures.json` freezes the UUIDv5
  identity contract clients rely on; never change it.
- Collation is part of the plan: fold ids with `lower(... COLLATE "C")` plus
  the strict `macro|` prefix so the scoped expression indexes apply, and keep
  search candidate ids in the default collation or joins lose their indexes.
- Never join `email_contacts` on the address (a trigram probe per person
  searched every mailbox: ~55 s); read the viewer's book by mailbox and sort
  it in byte order.
- Each list has its own partial index and statement
  (`src/outbound/repository/directory/list_members/`); keep them partial, and
  give a new list its own index and statement.
- An empty lookup never means "all contacts"; reads and pages are bounded
  (500 ids, 5 s statement timeout).
- Account deletion queues `UserDeleted` just before deleting the profile, and
  `delete_user_lists` fails while it exists; refused messages land in
  `contacts-dlq-<stack>` with no replay. The worker deletes a message only
  after processing it; the local queue has no DLQ and redelivers every 30 s.
- Spans and logs record counts, kinds and message ids, never user ids (they
  are emails). Each worker message is its own root span parented on the
  publisher's `traceparent` (`src/trace_context.rs`).
- Picture fan-out (`picture-fanout`) pages audiences 500 at a time and
  notifies both the legacy and list-aware audiences while reads ramp.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/security.md`
