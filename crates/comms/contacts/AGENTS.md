# contacts

Who each user knows, from messages, calls, inboxes and explicit relationships.
It is mid-cutover from the legacy graph (`contacts_connections`) to the
list-aware directory (`contact_list_members`, `contact_inbox_members`): reads
flip per viewer on PostHog `contacts-list-reads` (a failed flag load means
legacy), list-aware writes on the global `contacts-list-writes`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- Turn `contacts-list-writes` on only once every contacts worker runs a
  release that parses `DirectoryChange`; older workers delete it as
  unparseable. Inbox writes keep writing the legacy edge first so the old
  read path stays complete.
- `teammates` is computed at read time, never stored.
- `core/src/models/contact/identity-fixtures.json` freezes the UUIDv5
  identity contract clients rely on; never change it.
- Collation is part of the plan: fold ids with `lower(... COLLATE "C")` plus
  the strict `macro|` prefix so the scoped expression indexes apply, and keep
  search candidate ids in the default collation or joins lose their indexes.
- Never join `email_contacts` on the address (a trigram probe per person
  searched every mailbox: ~55 s); read the viewer's book by mailbox and sort
  it in byte order.
- Each list has its own partial index and statement
  (`outbound/src/repository/directory/list_members/`); a new list gets both.
- An empty lookup never means "all contacts"; reads and pages are bounded
  (500 ids, 5 s statement timeout).
- Account deletion queues `UserDeleted` just before deleting the profile, and
  `delete_user_lists` fails while it exists; refused messages land in
  `contacts-dlq-<stack>` with no replay. The local queue has no DLQ and
  redelivers every 30 s.
- Spans and logs record counts, kinds and message ids, never user ids (they
  are emails). Each worker message is its own root span parented on the
  publisher's `traceparent` (`src/trace_context.rs`).
- Picture fan-out pages audiences 500 at a time and notifies both the legacy
  and list-aware audiences while reads ramp.

## Checks

- `just rust-test -p contacts_core -p contacts_inbound -p contacts_outbound --all-features -- --test-threads=2` (local MacroDB,
  `SQLX_OFFLINE` unset).
- Plan pins at 100k rows: `outbound/src/repository/directory/test/plans.rs`
  and `just rust-test -p contacts_core -p contacts_inbound -p contacts_outbound --all-features '::case_lookup::' --
  --test-threads=2 --nocapture`.
- Decode backfill inbox providers through `InboxProvider`; an IMAP owner must not
  stop later owners from being backfilled.
