# chat

AI chats and chat messages: storage, sharing, HTTP and toolset adapters, and
`macro.chats` lifecycle events (schema in `README.md`). `PLAN.md` is an
in-progress plan for user-level resolved attachments: check its "What's
Broken" section before assuming it's finished. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p ai_chat_core -p ai_chat_inbound -p ai_chat_outbound` (`SQLX_OFFLINE` unset).

## Gotchas

- Kafka events key on the chat's bare UUID (no `chat|` prefix); `chat.updated`
  metadata describes the requested PATCH: an omitted field serializes as
  `null`, and `project_id: ""` means "removed from its project".
- Sharing a chat with a team is gated through `SharePermission.team_share_*` and
  only the persisted owner may set `teamShareAccessLevel`.
- `FREE_MODEL` is published as the `FreeTierModel` OpenAPI schema; the web
  client's free tier is generated from it. After changing it, run
  `bun run gen-api document-cognition` in `apps/web` and update the web model
  catalog if the id is new (`agent_harness_service` tests the published schema).
- `patch_chat_handler` refuses a share permission change from a scoped agent
  session (`agent_correlation::context::refuse_sharing`, 403); a new sharing
  field that isn't a grant joins that check. Creating or moving a chat into a
  folder calls `project_grants::refuse_filing_in` in the transaction that
  writes `projectId`.
