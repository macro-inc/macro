# messages

## What it is

Messaging and discussions: anchored discussions on channels, documents and
other entities. Owns the models, authorization, mentions, message notification
policy, and the HTTP, Postgres and delivery adapters, feature-gated so callers
pull in only what they need.

## Start here

- `src/domain/models.rs`: message and thread models.
- `src/domain/service.rs` + `src/domain/ports.rs`: use cases and ports.
- `src/domain/api.rs`: `MessageServiceApi`, the boundary every adapter calls.
- `src/inbound/axum_router.rs`: HTTP (feature `inbound`).
- `src/inbound/toolset.rs`: Discussion AI tools (`ReadDiscussion`, `Comment`,
  `EditComment`, `DeleteComment`, `ResolveComment`; feature `ai_tools`).
- `src/domain/discussions.rs`: a parent's live threads, shared by
  `ReadDiscussion` and the document comment reader.
- `src/outbound/pg_message_repo.rs`: Postgres (feature `outbound`);
  `src/outbound/connection_gateway.rs`, `src/outbound/broker.rs`: delivery.

## Scope

- Not here: channel membership and chat logic → `channels`, `chat`; who is
  notified in general → `model_notifications`.

## Boundaries

- Depends on (by feature): `entity_access`, `model`, `properties`,
  `model_notifications`, `notification`, `initiative`, `macro_event_broker`.
- Used by: agent crates (`agent_harness`, `agent_session`, `agent_trigger`,
  `ai_tools`, `bots`, `coding_agent_worker`), `channels`, `crm`, `documents`,
  `lexical_client`, `soup_realtime`, `webhook` and others.

## Recipes

- Add a use case: port in `src/domain/ports.rs` → `src/domain/service.rs` →
  `src/domain/api.rs` → `src/inbound/axum_router.rs`.
- Add a delivery channel: `src/domain/delivery.rs` → adapter under
  `src/outbound/` → feature-gate it in `Cargo.toml`.

## Checks

- `cargo test -p messages --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- Most modules are feature-gated (`ai_tools`, `annotations`, `broker`,
  `delivery`, `inbound`, `outbound`, `ports`, `schema`); check `[features]`
  before adding a dependency edge.
- `DiscussionParentType::from_parent` is exhaustive: a new `MessageParent`
  variant decides there whether the AI tools address it.
- A new `ThreadAnchor` kind needs a migration admitting its `type` in
  `comms_message_threads_anchor_check` (`NOT VALID`, then `VALIDATE`) and a
  round-trip test in `src/outbound/pg_message_repo/test.rs`; service tests use
  an in-memory repo and never meet the constraint.
- New posts use the message sender receipt to keep signed code-mode attribution;
  every other operation uses the caller receipt. Tools change a message as their
  bot only when `Message::posted_by_bot_for` says it posted for the caller.
- `triggered_via` (the client name on `MessageAttribution::ActingUserVia`) is a
  display label only; over HTTP it comes only from the signed `agent_via` claim,
  never the request body. `attribution` stays server-set.
- `notification_policy` only narrows who is notified; `Silent` notifies no one
  but delivery, search, mention events and agent triggers still run. Non-channel
  parents accept only `Default` over HTTP, since their delivery grants access.
- A finalized bot reply carries `completed_reply` so agent triggers treat it as
  a new post; streaming updates and ordinary edits never do.
- Every composition that posts or edits calls `with_media_sizes`, so
  `static/image` and `static/video` attachments get sizes; stored sizes are
  never re-read. Local stacks can't measure and post unsized.
- Only `ensure_call_root` creates `MessageKind::CallRoot` messages. Deleting a
  call chat's first message tombstones only that message.
- `src/outbound/record_merge.rs` moves a merged CRM record's messages and threads
  in one statement: the root key isn't deferrable.

## Related

- Rules: `.agents/rules/rust/architecture.md` · `.agents/rules/rust/db.md`
- Skill: `collab-surface-core`
