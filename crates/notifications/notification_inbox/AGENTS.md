# notification_inbox

The unified notifications inbox: the viewer's pending notifications grouped by
the entity they are filed under and cut into rows (`core/src/rows.rs`), on
the shared feed layer `crates/search/feeds/attention_feed`. A new notification kind follows
[add a notification kind](../../../docs/guides/add-notification-kind.md). Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `just rust-test -p notification_inbox_core -p notification_inbox_outbound --all-features`; clear storage
  transactions: `just rust-test -p notification_core -p notification_inbound -p notification_outbound bulk_action`.

## Gotchas

- Groups use `CandidateKeying::FiledEntity`: a channel's group holds its
  threads, so channel rows partition the channel's notifications.
- Team joins stack on one row per team, so the existing per-row GraphQL
  limit also bounds team-join previews in pages and live patches. The active
  edge still reads the full stack for counts, seen, done and clear.
- `place_event` is exhaustive on purpose. A ping never gets its own row type;
  it lands on its entity's row (`ping_slot`), so a new linkable entity kind
  needs a slot there. Add kinds Chat's sidebar shows to `unread_in_chat`.
- Row, actor and action kinds only grow; never repurpose or remove values.
- Only rows have an `id` in GraphQL (the client cache treats any `id` as
  entity identity); other inbox types use `groupId`, `targetId`, etc. Row
  buttons act through the target's own API.
- Row contents never depend on the scope; scopes only filter, so the web cache
  can normalize rows across inboxes. Scopes match `row_type` or
  `also_listed_as` for pages, live changes and clears alike.
- A clear belongs to the server: stored with frozen scope and `as_of`, applied
  in chunks, each one transaction under a lease, and resumed by
  `claim_stalled_clears`. Never keep clear progress in memory. A clear with no
  kinds is refused.
- Undo restores from the ledger, skips notifications changed since, and takes
  the clear's lease (which stops a running clear).
- Unread counts come from the same row rules as pages, never from notification
  state alone; reads stop at `UNREAD_ROWS_COUNTED` per entity type, and
  `recount_unread_rows` reads only changed groups.
