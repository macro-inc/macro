# messages

## What it is

The messaging/discussions feature: anchored discussions on channels and
documents. This domain crate owns the models, authorization, and the
HTTP/Postgres/delivery adapters, feature-gated so callers pull in only what
they need.

## Start here

- `src/domain/models.rs`: shared message/thread models.
- `src/domain/service.rs` + `src/domain/ports.rs`: use-case orchestration and
  the repository/delivery ports (feature `ports`).
- `src/domain/api.rs`: `MessageServiceApi`, the boundary HTTP/agents/channel
  adapters call through.
- `src/inbound/axum_router.rs`: the HTTP surface (feature `inbound`).
- `src/inbound/toolset.rs`: the AI tools for any entity's Discussion
  (`ReadDiscussion`, `Comment`, `EditComment`, `DeleteComment`,
  `ResolveComment`; feature `ai_tools`), addressed by parent kind and id or by
  a thread or comment id alone. `DiscussionParentType::from_parent` is
  exhaustive: a new `MessageParent` variant decides there whether the tools
  address it.
- `src/domain/discussions.rs`: a parent's live threads with all replies, the
  read both `ReadDiscussion` and the document comment reader share.
- `src/domain/service/guest_chat.rs` + `src/inbound/guest_chat.rs`: live guest
  call discussions; the call domain verifies RTC credentials and membership.
- `src/outbound/pg_message_repo.rs` + `pg_discussion_context.rs`: Postgres
  adapters (feature `outbound`).
- `src/outbound/connection_gateway.rs`, `notification_sender.rs`, `broker.rs`:
  realtime/notification delivery adapters (features `outbound`/`broker`).
- `src/domain/service/link_previews.rs`: channel message link previews, stored
  in `comms_message_link_previews`. `src/inbound/link_preview_consumer.rs`
  (feature `kafka_consumer`) runs them from `macro.messages`;
  `src/outbound/unfurl_link_previews.rs` (feature `link_previews`) reads pages,
  and `src/outbound/flagged_link_previews.rs` decides who has them.
- `src/outbound/static_media_sizes.rs`: `StaticFileMediaSizes`, the
  `StaticMediaSizes` port over the static file client (feature
  `static_media`); it reads an image's first bytes and a video's movie box by
  byte range, through `crates/media_shape`.

## Scope

- Owns: message and discussion domain logic, mentions, notification policy
  for messages, and their delivery/storage adapters.
- Not here: channel membership and chat domain logic → `channels`, `chat`;
  who gets notified in general → `model_notifications`.

## Boundaries

- Depends on (by feature): `entity_access` (ports/inbound), `model` (annotations),
  `properties`/`models_properties`/`model_notifications`/`notification`
  (delivery), `initiative` (outbound), `macro_event_broker`/`macro_event_topics`
  (broker), `kafka_util` (kafka_consumer), `unfurl` and `feature_flags`
  (link_previews).
- Used by: `agent_harness`, `agent_session`, `agent_trigger`, `ai_tools`, `bots`,
  `channel_bots`, `channels`, `coding_agent_worker`, `crm`, `documents`,
  `lexical_client`, `lexical_mention_extractor`, `macro_db_client`,
  `soup_realtime`, `webhook`.

## Recipes

- Add a message use case: `src/domain/ports.rs` (port) → `src/domain/service.rs`
  → `src/domain/api.rs` → `src/inbound/axum_router.rs`.
- Add a delivery channel: `src/domain/delivery.rs` → new adapter under
  `src/outbound/` → feature-gate it in `Cargo.toml`.

## Checks

- `cargo test -p messages --all-features` (`SQLX_OFFLINE` unset).

A finalized bot reply (`NotifyAsPostedMessage` edit by the bot itself) carries
`completed_reply` on its patch event so agent triggers evaluate it like a new
post; streaming updates and ordinary edits never do.

A bot post made for a user through a named client (an MCP client on the public
MCP) uses `MessageAttribution::ActingUserVia`; the client's self-reported name is
stored in `comms_messages.triggered_via` beside `triggered_by`, and clients show
the post as that client's ("Claude Code · Agent · from <user>"). It is a display
label only. Over HTTP the label comes only from the signed `agent_via` claim of
a code-mode token, never from the request body.

A channel post's `notification_policy` is part of the request: any caller may
quiet its own post, since every policy only narrows who is notified. `Silent`
notifies no one, mentions and first-message notifications included, while delivery,
realtime, search, mention events and agent triggers still run. Other parents
accept only `Default` over HTTP, because their discussion delivery also grants
mentioned people access. `attribution` stays server-set.

New posts use the message sender receipt to retain signed code-mode agent
attribution. All other operations use the caller receipt so attribution cannot
grant users another agent invocation's edit, deletion, or reaction authority.
The AI tools follow the same rule: `EditComment`, `DeleteComment` and the
channel message tools change a message as their bot only when
`Message::posted_by_bot_for` says the bot posted it for the caller
(`triggered_by`); every other message is changed with the caller's receipt.

## Gotchas

- Posts and edits fill in the size of each `static/image` and `static/video`
  attachment sent without one (`MessageService::fill_media_sizes`), so every
  client can reserve its space. Every composition that posts or edits for
  people or agents calls `with_media_sizes`; the default reads nothing and
  logs each unsized upload as unreadable. A file already on the message keeps
  its stored size and is never re-read: the repository matches attachments by
  file and size, so a new size would replace the row. A file that can't be
  measured (an unknown format, a failed read, 5 s) keeps no size and still
  posts, logged as a warning; clients draw a fallback box for it. The local
  stack's static file URL is the API service, which serves no `/file/{id}`,
  so local posts stay unsized.

- A new `ThreadAnchor` kind also needs a migration that admits its `type` in
  `comms_message_threads_anchor_check` (a `NOT VALID` add, then a `VALIDATE`),
  and a round-trip test in `outbound/pg_message_repo/test.rs`: the service
  tests run on an in-memory repository and never meet the constraint.
- `outbound/record_merge::merge_discussions_in` moves a merged CRM record's
  messages and thread rows in one statement: the thread's key to its root
  is not deferrable and is checked at the statement's end.
- `MessageKind::CallRoot` messages stand for a channel call. Only `ensure_call_root` creates them, and
  they announce themselves with `MessageChange::CallRootPosted`, which reaches viewers and nothing else.
- Link previews are recomputed for every channel post and patch, wherever it
  was posted: the `message-link-previews` consumer in DSS calls
  `refresh_link_previews`, which picks links through the lexical service's
  `/link-previews` (deploy it before DSS), keeps stored previews of links
  still present, writes only while the message text is unchanged, and
  publishes `link_previews_updated` to the channel alone. Refreshes are
  best-effort: a failed or interrupted one leaves the message without cards.
  A message's sender, and nobody else, can remove its previews
  (`remove_link_previews`, `DELETE …/items/{id}/link_previews`): that deletes
  them, sets `comms_messages.link_previews_suppressed`, and publishes the same
  `link_previews_updated`. A suppressed message is skipped by every later
  refresh, and the guarded write refuses one already under way.
- Link previews follow the `enable-link-previews` flag (`LinkPreviewGate`,
  `outbound/flagged_link_previews.rs`), read for the message's author: its
  sender, or the person who triggered a bot's reply. Unprompted bot posts and
  call guests get none (a refresh clears cards stored while the author had
  them), and a flag that can't be read counts as off. A message linking
  nothing never reads the flag. Removal
  checks the caller's flag and answers 404 while it is off. The web app reads
  the same key to show the cards and the remove button.
- A call chat's first message is a normal `MessageKind::Message` root; deleting it tombstones only
  that message and keeps the thread and replies available for later posts.
- Most modules are feature-gated (`ai_tools`, `annotations`, `broker`,
  `delivery`, `inbound`, `kafka_consumer`, `link_previews`, `outbound`, `ports`,
  `schema`, `static_media`); a caller enabling the wrong
  combination gets a missing-module compile error, not a runtime one — check
  `Cargo.toml`'s `[features]` table before adding a dependency edge.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md` ·
  Skill: `collab-surface-core`
