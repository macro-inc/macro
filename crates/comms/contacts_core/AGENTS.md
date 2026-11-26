# contacts_core

## What it is

Part of Contacts: the contact graph, meaning who each user knows, built from
message and call activity and explicit relationships. Models, the ports the
adapters implement, and `ContactsDomainService`. HTTP and the SQS worker are
`crates/comms/contacts_inbound`; the Postgres, SQS and connection gateway
adapters are `crates/comms/contacts_outbound`.

## Start here

- `src/service.rs`: the contacts use cases (`domain::service`), including bounded ID pages through `ContactsPageService`; the deployed full-list API is unchanged.

- `src/service/directory.rs`: bounded enrichment, search, and membership-first lookup. Search is ID-ordered, not ranked: at most four 500-row batches are named per request, and empty results may have a continuation. Every returned contact carries `lists`, read once per call from `ContactListReader::contact_lists` for the returned ids only (for search, the matches), whichever store chose them, so a contact only the legacy graph returns has none.

- `src/list_reads.rs`: the per-viewer read cutover. `FlaggedContactReads` serves `ContactsPageService` (pages, lookups), `ContactsService` (`query_contacts`, the full listing paged 500 at a time; `query_contacts_among`, requested ids looked up 500 at a time — the default filters the full listing), `PeopleSearchService` (the list-aware search; a legacy search's matches get their lists from `contact_lists`), `PeopleNamingService` (the named-people read, lists filled the same way) and `CorrespondentsService` (the list-aware path returns only inbox contacts; the legacy one the whole directory) from the legacy graph or `ContactListReader`, by the PostHog flag `contacts-list-reads` loaded for the viewer. Each viewer's answer is kept 5 minutes per process; a failed or missing load means the legacy graph and is kept too. `ContactListReads::optional(None)` (a deployment without a PostHog key) means the legacy graph for everyone. Evaluated in every environment, local included (target `environment = local` to try it). Composed by DSS (GraphQL contacts, `database_sql_runner` people, the SSE contact audience), `contacts_service` (`GET /contacts`, `GET /contacts/search`; optional `POSTHOG_API_KEY`), `authentication_service` (the team domain notice's correspondents, through `teams`' `ContactsColleagueDirectory`) and `agent_tools` (agents' `macro.people`). The picture fan-out has no viewer and notifies both audiences.

- `src/models/contact.rs`: viewer/person-derived normalized identity and nullable resolved names; email fallback stays with the consuming surface. `contact/identity-fixtures.json` freezes the UUIDv5 contract for viewer-scoped point reads; keep it stable for clients.

- `src/models/page.rs`: page sizes (default 100, maximum 500) and original per-row positions, distinct from canonicalized user IDs. Short/empty pages may still have continuations.

- `src/models/query.rs`: 512-byte normalized subsequence searches (including the local-part label fallback plus email), exact/first-name reference predicates applied before limiting and at most 500 raw lookup IDs, deduplicated without reordering; empty lookup never means all contacts.

- `lookup_contact_ids` (through DSS's `FlaggedContactReads`, so it follows the subscriber's flag) also backs the webhook SSE contact audience (`document_storage_service` `stream_contacts` adapter): one exact lookup of the event's user in the subscriber's directory per subscriber per event.

- `src/models/list.rs`: the directed, list-aware directory (tables `contact_list_members` and `contact_inbox_members`, replacing `contacts_connections`). `ContactList` keys (`teammates` is computed at read time, never stored; `interacted`, `invited`, `gmail`, `outlook`) and `InboxSource` (owner, `email_links` id, provider).

- `ContactListIngress` (`src/ports.rs`, implemented by `SqsContactsIngress`) is the producer API: `record_interactions` (mutual, chunked to 10 users × 500 peers per message), `record_inbox_contacts` (directed, 500 per message), `directory_changed` (notify only; more than 500 changed ids are sent as unknown) and `user_deleted`. Each publishes a `DirectoryChange` (`src/models/messages.rs`, tagged by `type`); `ContactsMessage` tries it before the untagged legacy shapes.

- `src/list_writes.rs`: the rollout gate for list-aware messages. Producers wrap their ingress in `ListWritesGate`, whose `ContactListIngress` calls send nothing until the global PostHog flag `contacts-list-writes` is on (service context `contacts-list-writes`, read at most once a minute; on in a local stack, off without a PostHog key or when a read fails). `ContactsIngress` (legacy messages) passes through ungated. Workers released before `DirectoryChange` delete it as unparseable, so turn the flag on only once every contacts worker runs a release that reads it.

- `src/backfill.rs` (`DirectoryBackfill`, driven by `contacts_service`'s `contacts_backfill` bin): fills `interacted`, `gmail` and `outlook` from channels, the April 2026 `contacts_backfill_outbox` snapshot, DMs with a person's message and legacy edges an owner's inbox explains, through `ContactListRepository`, and first sweeps rows left by deleted accounts (`OrphanedListRows`: list rows whose owner has no "User" row, `interacted` rows whose contact has none; an id matches an account by id or address); `audit` classifies every legacy edge direction (`backfill/audit.rs`) and projects `interacted` rows by channel size. `backfill/channels.rs` holds every channel's Macro members in memory so the audit never joins per edge. Reads are keyset pages behind `LegacyDirectorySource` (`../contacts_outbound/src/repository/backfill/*.sql`).

- `src/ports.rs`: the traits `inbound`/`outbound` implement.

- `src/service/picture_fanout.rs`, `../contacts_inbound/src/user_picture_consumer.rs`, `../contacts_outbound/src/picture_gateway.rs` (`picture-fanout` feature): `macro.users` `user.picture_changed` → pages the user's legacy neighbors (`contact_id_page`) and then everyone who has the user in their list-aware directory (`audience_page`), ≤500 per page, never the full list, and sends gateway message `user_picture_changed` `{"user_id"}` to each page (self included). While `contacts-list-reads` ramps nothing says which store a recipient reads, so both audiences are notified; someone in both gets it twice. The consumer (group `contacts-user-picture`) batches records for 250ms/100 records and fans out once per user per batch; failures retry 3× then are logged and skipped (realtime is best-effort). Hosted in `document_storage_service`; Kafka IAM is cluster-wide, so no infra change.

## Scope

- Owns: the contact graph and its use cases.
- Not here: CRM companies/contacts (external organizations) → `crates/databases/crm`;
  connection-level presence/relay → `crates/clients/connection_gateway_client`.

## Boundaries

- Depends on: `macro_user_id`, `subsequence_match`, `feature_flags`, `macro_env`,
  `chrono`, `tokio` (domain policy and synchronization).
- Used by: `graphql_contacts` (paged directory reads), `complete_graph`,
  `teams` (backfill on team join), `channels`, `database_sql_runner`, the
  adapter crates, and through the `contacts` facade the composition roots and
  `agent_tools`.

## Recipes

- Add an HTTP endpoint: `src/ports.rs` (port method) → `src/service.rs` →
  `contacts_inbound`'s `src/http.rs` (handler + router + swagger).

## Checks

- `cargo test -p contacts_core`

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/security.md`
