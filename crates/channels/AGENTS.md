# channels

## What it is

Chat's channel messages: channels, threads, reactions, attachments, DMs, and the
shared message store other domains (documents, CRM records, calls) comment on.

## Start here

- `src/domain/service.rs`, `src/domain/models.rs`: channel and message CRUD and
  policy.
- `src/domain/message_delivery.rs`, `src/domain/broker_events.rs`: realtime
  fan-out of new messages through the connection gateway.
- `src/domain/dm.rs`, `src/domain/historical.rs`: direct messages and DM reuse.
- `src/domain/side_effects.rs`: notifications, sharing and contacts after a write.
- `src/outbound/pg_channels_repo.rs`: storage.
- `src/outbound/channel_name.rs`: the viewer-dependent channel name and name
  search.

## Scope

- Owns: channels, messages, threads, reactions, DMs, channel access requests,
  and message-level attachment and reference sharing.
- Not here: labels → `crates/channel_labels`; calls → `crates/call`; built-in
  agent triggers → `crates/channel_bots`; document access requests →
  `crates/access_requests`; message receipts → `crates/messages`.

## Boundaries

- Depends on: `entity_access`, `macro_authorization`, `attachment` (feature),
  `model-entity`.
- Used by: many crates (`soup`, `soup_realtime`, `agent_harness`, `bots`,
  `call`, `graphql_channel`, `name_search`, `ai_tools`, ...): check callers
  before changing a public service method.

## Recipes

- Add a message field or mutation: `src/domain/models.rs` →
  `src/domain/service.rs` → `src/outbound/pg_channels_repo.rs` →
  `src/inbound/axum_router.rs`.
- Add a channel AI tool: `src/inbound/toolset.rs` (feature `ai_tools`).

## Checks

- `cargo test -p channels --all-features` (`SQLX_OFFLINE` unset); repository
  tests are feature-gated and skipped without it.

## Gotchas

- Every message write goes through this crate's domain service; don't add a
  parallel message path elsewhere.
- Channel deletion is authorized only in `ChannelServiceImpl::delete_channel`,
  which REST and permanent entity deletion both call.
- `src/outbound/channel_name/match_channel_names.sql`, `historical::find_dm` and
  the by-id channel list read look rows up by key behind `OFFSET 0` fences,
  under statement timeouts. Keep that shape: generic plans for viewers in
  thousands of channels took seconds or read whole tables.
- A list page's cursor comes from each channel's own activity row; a channel
  without one moves the cursor and the next page skips channels.
- Notification filters read `user_notification`'s copied entity columns, never a
  join to `notification`, which walks every user's history on the channel.
- A bot message posted for a person shares, as that person, only items that bot
  created for them in the thread (`PgAgentCreations`); anything else fails safe
  as unshared.
- Comment attachment references are authorized through the
  `CommentParentAccess` port; a service built without
  `with_comment_parent_access` withholds them.
- `EditChannelMessage` / `DeleteChannelMessage` act as the bot only on a message
  that bot posted for the caller (`Message::posted_by_bot_for`).
- In an agent DM, a mention notifies only the DM's members.
- DM invitation emails stay distinct from channel invites; don't merge templates.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`
- Docs: `crates/messages/AGENTS.md` (receipts)
