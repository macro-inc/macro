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
- `src/domain/changes.rs` + `src/domain/service/changes.rs`: authorized channel
  catch-up pages and 30-day change-log retention; `channel_changes` includes
  tombstones and the root of each changed reply, with 200 log rows per page.
- `crates/channel_change_db_utils`: owns counter/log SQL; message adapters pass
  transaction boundaries and policy limits to it, then map rows to domain types.
  DSS composes atomic activity logging; the call repository appends root changes.
- `src/domain/timeline_updates.rs`: live channel timeline updates for the
  `channelTimelineUpdates` subscription. `ChannelTimelineRealtime` wraps channel
  realtime delivery, hydrates each sequenced change once with
  `load_message_changes` and publishes it to the participants delivery read;
  `ChannelActivityUpdates` publishes sequenced activity the same way;
  `ChannelTimelineFanout` (feature `realtime`) hands each update to the
  process's subscribers from memory, mapped once and shared. It opens its topic
  when it runs and refuses subscribers until then, so a missing topic neither
  stops the process nor leaves a subscriber waiting in silence.
- `src/outbound/channel_timeline.rs`: the `macro.channel_timeline` event, keyed
  by channel, its broker publisher, and the ungrouped consumer every serving
  process reads it with (feature `consumer`). The publisher sizes records
  for Kafka's default limit: an update too large, or over the broker's own limit,
  goes out `truncated`, as a hint to read the changes page, and a large audience
  is split across records. Any other failed publish is lost: clients catch up.
- `src/domain/api.rs`: `MessageServiceApi`, the boundary HTTP/agents/channel
  adapters call through; `thread_page` adds bounded reply windows while
  `get_thread` preserves the complete REST thread read.
  `post_once`, `patch_once`, `delete_once` and `react_once` are for callers that
  replay a write (the GraphQL channel mutations): a repeated client id returns
  the stored message, an edit the message already shows returns it unwritten,
  and a repeated delete returns the tombstone to a caller that could have
  deleted it. A first `post_once` accepts an id minted up to 30 days ago, and
  `AttachmentChange::DeltaOnce` skips an added entity the message already holds.
  Compare a replay with the message as it is stored: attachment types through
  `stored_attachment_type`, mentions without their order. Each answers a
  `WrittenMessage`, whose `seq` is the one the write committed or, for a replay,
  the channel counter read before the message; never the counter read after a
  write, which may be past it.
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
  adapters (feature `outbound`); `pg_message_repo/thread.rs` pages replies
  by `(import_order NULLS LAST, created_at, id)` using the thread-order index.
- `src/outbound/pg_message_repo/write_hydration.rs`: channel writes hydrate in
  one indexed statement (plus a bot lookup when needed); other parents keep
  their existing statements.
- `src/outbound/pg_message_repo/change_log.rs`: append channel changes as the
  final statement before commit; other message parents run no extra statements.
- `src/outbound/connection_gateway.rs`, `notification_sender.rs`, `broker.rs`:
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

- Depends on (by feature): `entity_access` (ports/inbound), `model` (annotations),
  `properties`/`models_properties`/`model_notifications`/`notification`
  (delivery), `initiative` and `channel_change_db_utils` (outbound), `activity` models,
  `macro_event_broker`/`macro_event_topics` (broker), `broadcast` (realtime),
  `kafka_util`/`rdkafka` (consumer).
- Used by: `agent_harness`, `agent_session`, `agent_trigger`, `ai_tools`, `bots`,
  `calendar_service`, `call`, `channel_bots`, `channels`, `coding_agent_worker`,
  `crm`, `documents`,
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

- Acquire process-wide parent admission before a message write takes a database
  connection; retain the permit through commit. The shared gate admits four
  writes per `(entity type, id)` and rejects a two-second wait as retryable
  `MessageError::Contended`. Caller-owned transactions acquire admission first.
  Channel counter appends retain a five-second lock-timeout guard; ordinary
  statement cancellation remains a repository error.
- Channel change rows retain 30 days of history; the calendar outbox worker
  runs their hourly prune even when calendar sync is disabled. A prune round
  runs at most ten 10,000-row transactions and reports `more`; the worker then
  runs the next round five seconds later, on its own deadline, so a backlog
  never stalls its other work, even while a calendar backlog skips the wait. One pruner runs at a time (advisory lock); never add `SKIP LOCKED`. Changes
  pages cover 200 rows; a pruned position, a reset row, or a lag over 1,000
  requires a fresh snapshot. Realtime pushes carry the committed sequence.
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
- Channel change-log rows and their counters are read in one snapshot; retention
  removes a prefix, so the first retained sequence minus one is the resume floor.
  Keep counters after pruning so sequence numbers are never reused.
- A call chat's first message is a normal `MessageKind::Message` root; deleting it tombstones only
  that message and keeps the thread and replies available for later posts.
- Most modules are feature-gated (`ai_tools`, `annotations`, `broker`,
  `consumer`, `delivery`, `inbound`, `outbound`, `ports`, `realtime`, `schema`); a
  caller enabling the wrong combination gets a missing-module compile error, not a runtime one — check
  `Cargo.toml`'s `[features]` table before adding a dependency edge.
- Every composition root of `ChannelMessageDelivery` wraps its realtime in
  `ChannelTimelineRealtime`; a writer that doesn't publishes nothing to
  `channelTimelineUpdates`. Call end/delete, the call cleanup trigger for a
  removed user and historical-import resets also advance the sequence with no
  update. Subscribers catch up at the gap the next update shows, or on reconnect.

- Thread summaries count live replies on each page. With stale statistics after a
  very large import, an ordinary-reply page can also scan that thread's imported
  prefix; keep this cost visible when changing the thread queries.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md` ·
  Skill: `collab-surface-core`
