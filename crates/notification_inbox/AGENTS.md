# notification_inbox

## What it is

The unified notifications inbox: the viewer's pending notifications grouped
by the entity they are filed under and cut into rows (channel thread or top
level, entity comments, email thread, task, pull request, request, agent
session, and more). Built on the shared feed layer, `crates/attention_feed`.

## Start here

- `src/domain/rows.rs`: the row rules (`place_event`, `ping_slot`,
  `also_listed_as`, `actions`).
- `src/domain/service.rs`: page, recompute, done, clear, seen and undo;
  stored clears (`start_clear`, `run_clear`, `undo_clear`,
  `claim_stalled_clears`).
- `src/domain/service/unread.rs`: sidebar unread counts without paging.
- `src/domain/policy.rs`: which groups the inbox lists.
- `src/outbound/gateway_clear_updates.rs`: clear updates over the connection
  gateway (feature `outbound`).

## Scope

- Owns: row kinds, row ids (`<group id>#<slot>`), shown and hidden
  notifications, row state, inbox membership.
- Not here: paging, refill and live batching → `crates/attention_feed`;
  GraphQL → `crates/graphql_notification_inbox`; candidate SQL and access
  gates → `crates/soup`; clear storage → `crates/notification`
  (`BulkActionStore`).

## Recipes

- New notification kind: `place_event` in `src/domain/rows.rs` (exhaustive on
  purpose) → a row type in `src/domain/models.rs` → GraphQL inputs → a test in
  `src/domain/rows/test.rs`; add it to `unread_in_chat` if Chat's sidebar
  shows it. See `docs/guides/add-notification-kind.md`.
- Row button: `actions` in `src/domain/rows.rs` → `InboxRowActionKind` → its
  GraphQL enum; the client acts through the target's own API.

## Checks

- `cargo test -p notification_inbox --all-features`; clear storage
  transactions: `cargo test -p notification bulk_action`.

## Gotchas

- Groups use `CandidateKeying::FiledEntity`: a channel's group holds its
  threads, so channel rows partition the channel's notifications.
- A ping never gets its own row type; it lands on its entity's row
  (`ping_slot`), so a new linkable entity kind needs a slot there.
- Row, actor and action kinds only grow; never repurpose or remove values.
- Only rows have an `id` in GraphQL (the client cache treats any `id` as
  entity identity); other inbox types use `groupId`, `targetId`, etc.
- Row contents never depend on the scope; scopes only filter, so the web
  cache can normalize rows across inboxes. Scopes match `row_type` or
  `also_listed_as` for pages, live changes and clears alike.
- A clear belongs to the server: stored with frozen scope and `as_of`,
  applied in chunks, each one transaction under a lease, and resumed by
  `claim_stalled_clears`. Never keep clear progress in memory. A clear with
  no kinds is refused.
- Undo restores from the ledger, skips notifications changed since, and takes
  the clear's lease (which stops a running clear).
- Unread counts come from the same row rules as pages, never from
  notification state alone; reads stop at `UNREAD_ROWS_COUNTED` per entity
  type, and `recount_unread_rows` reads only changed groups.

## Related

- Rules: `.agents/rules/rust/architecture.md` · `crates/attention_feed/AGENTS.md`
