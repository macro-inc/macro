# messages

## What it is

The messaging/discussions feature: anchored discussions on channels and
documents. This domain crate owns the models, authorization, and the
HTTP/Postgres/delivery adapters, feature-gated so callers pull in only what
they need.

## Start here

- `core/src/models.rs`: shared message/thread models.
- `core/src/service.rs` + `core/src/ports.rs`: use-case orchestration and
  the repository/delivery ports (feature `ports`).
- `core/src/api.rs`: `MessageServiceApi`, the boundary HTTP/agents/channel
  adapters call through.
- `inbound/src/axum_router.rs`: the HTTP surface (feature `inbound`).
- `inbound/src/toolset.rs`: the AI tools for any entity's Discussion
  (`ReadDiscussion`, `Comment`, `EditComment`, `DeleteComment`,
  `ResolveComment`; feature `ai_tools`), addressed by parent kind and id or by
  a thread or comment id alone. `DiscussionParentType::from_parent` is
  exhaustive: a new `MessageParent` variant decides there whether the tools
  address it.
- `core/src/discussions.rs`: a parent's live threads with all replies, the
  read both `ReadDiscussion` and the document comment reader share.
- `core/src/service/guest_chat.rs` + `inbound/src/guest_chat.rs`: live guest
  call discussions; the call domain verifies RTC credentials and membership.
- `outbound/src/pg_message_repo.rs` + `pg_discussion_context.rs`: Postgres
  adapters (feature `outbound`).
- `outbound/src/connection_gateway.rs`, `notification_sender.rs`, `broker.rs`:
  realtime/notification delivery adapters (features `outbound`/`broker`).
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

- Core uses `activity_core` timeline types, `entity_access_core` receipt/service contracts and
  `macro_event_broker_core` envelopes; transport and database implementations
  stay in the adapters. The facade preserves the original optional
  `entity_access` activation for existing ports/inbound callers. That facade
  edge is optional; Activity activation remains on the facade for compatibility.
  Selected inbound and outbound adapters require the
  entity-access ports unconditionally.
- `messages_core::events::{MessageTopicEvent, MessageMacroEvent}` (feature
  `broker`) holds the same wire envelopes re-exported at the legacy outbound
  broker path. Event metadata, keys, serialization and publication order stay
  unchanged; publication itself stays in outbound.
- Depends on (by feature): `entity_access` (inbound adapters), `shared_types` (annotations),
  `properties`/`properties_types`/`model_notifications`/`notification`
  (delivery), `macro_event_broker`/`macro_event_topics`
  (broker).
- Used by: `agent_harness`, `agent_session`, `agent_trigger`, `agent_tools`, `bots`,
  `channel_bots`, `channels`, `macrod`, `crm`, `documents`,
  `lexical_client`, `lexical_mention_extractor`, `macro_db_client`,
  `soup_realtime_inbound`, `webhook`.

## Recipes

- Add a message use case: `core/src/ports.rs` (port) → `core/src/service.rs`
  → `core/src/api.rs` → `inbound/src/axum_router.rs`.
- Add a delivery channel: `core/src/delivery.rs` → new adapter under
  `outbound/src/` → feature-gate it in `Cargo.toml`.

## Checks

- Test `messages_core` and `messages_inbound` individually.
- Test `messages_outbound` against explicitly selected owned Postgres; retain
  the original SQLx migrator and fixture inputs.
- `cargo test -p messages --all-features` checks the facade.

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
  and a round-trip test in `outbound/src/pg_message_repo/test.rs`: the service
  tests run on an in-memory repository and never meet the constraint.
- `outbound/record_merge::merge_discussions_in` moves a merged CRM record's
  messages and thread rows in one statement: the thread's key to its root
  is not deferrable and is checked at the statement's end.
- `MessageKind::CallRoot` messages stand for a channel call. Only `ensure_call_root` creates them, and
  they announce themselves with `MessageChange::CallRootPosted`, which reaches viewers and nothing else.
- A call chat's first message is a normal `MessageKind::Message` root; deleting it tombstones only
  that message and keeps the thread and replies available for later posts.
- Most modules are feature-gated (`ai_tools`, `annotations`, `broker`,
  `delivery`, `inbound`, `outbound`, `ports`, `schema`); a caller enabling the wrong
  combination gets a missing-module compile error, not a runtime one — check
  `Cargo.toml`'s `[features]` table before adding a dependency edge.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md` ·
  Skill: `collab-surface-core`
