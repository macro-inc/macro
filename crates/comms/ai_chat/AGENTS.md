# chat

## What it is

Part of AI chat: chats and chat messages, persistence, HTTP/toolset
adapters, and lifecycle events. See `README.md` for the Kafka event schema.

## Start here

- `core/src/lib.rs`: `ChatService`/`MessageService` — chat and message CRUD,
  copy, revert-delete, and project bookkeeping.
- `core/src/events.rs`: `chat.*`/`chat.message_*` events published to
  `macro.chats` (schema in `README.md`).
- `inbound/src/attachment.rs`: the `AttachmentService` impl for chat messages.
- `inbound/src/toolset.rs`: AI tools over chats (feature `ai_tools`).
- `outbound/src/postgres.rs`: storage.
- `PLAN.md`: in-progress plan for user-level resolved attachments — check its
  "What's Broken" section before assuming it's finished.

## Scope

- Owns: the `Chat`/`ChatMessage` tables, chat sharing/ownership, and message
  send/store/delete.
- Not here: channel messages → `crates/comms/channels`; model selection and provider
  calls → `crates/ai/agent_loop`.

## Boundaries

- Depends on: `attachment` (feature `attachment`), `entity_access_db_utils`,
  `share_permission_db_utils`, `macro_uuid`.
- Used by: `agent_tools`, `agent_inmem`, `soup_realtime_inbound`.

## Recipes

- Add a chat/message field or mutation: `core/src/lib.rs` → `outbound/src/postgres.rs`
  → `inbound/src/http/router.rs` (router) → emit/update the matching event in
  `core/src/events.rs`.

## Checks

- `cargo test -p ai_chat_core -p ai_chat_inbound -p ai_chat_outbound` (`SQLX_OFFLINE` unset).

## Gotchas

- Kafka events key on the chat's bare UUID (no `chat|` prefix); `chat.updated`
  metadata describes the requested PATCH — an omitted field serializes as
  `null`, and `project_id: ""` means "removed from its project" (see `README.md`).
- Sharing a chat with a team is gated through `SharePermission.team_share_*` and
  only the persisted owner may set `teamShareAccessLevel`.
- `FREE_MODEL` is published as the `FreeTierModel` OpenAPI schema; the web
  client's free tier is generated from it. After changing it, run
  `bun run gen-api document-cognition` in `apps/web`, update the web model
  catalog if the id is new (`agent_harness_service` tests the published schema).
- `patch_chat_handler` refuses a share permission change from a scoped agent
  session (`agent_correlation::context::refuse_sharing`, 403); a new sharing
  field that isn't a grant joins that check. Creating or moving a chat into a
  folder calls `project_grants::refuse_filing_in` in the transaction that
  writes `projectId`.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
