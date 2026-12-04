# bots

## What it is

Part of agent sessions: the bot entity itself (models, persistence, user or team
ownership, HTTP and AI-tool adapters) and the lifecycle events for bot mutations
that channel bots, agent triggers and memory build on.

## Start here

- `src/domain/service.rs` + `src/domain/models.rs`: bot CRUD policy and model.
- `src/domain/events.rs`: `bot.created` / `bot.updated` / `bot.deleted` on the
  `macro.bots` topic (`README.md` has the wire schema).
- `src/inbound/axum_router.rs`, `src/inbound/channel_webhook_router.rs`,
  `src/inbound/toolset.rs`: HTTP, channel-webhook and AI-tool adapters.
- `src/outbound/pg_bots_repo.rs`: Postgres repository (feature `outbound`).
- `src/domain/profile_fanout.rs` (feature `realtime`, run by DSS): pushes a
  changed bot's profile to its audience as `bot_profile_changed`.

## Scope

- Owns: bot CRUD, ownership, lifecycle events and the profile push.
- Not here: sessions, channel message triggers and trigger detection →
  `crates/agent_session`, `crates/channel_bots`.

## Boundaries

- Depends on: `harnesses` (ports), `channels` (ports), `entity_access`,
  `entity_registry`, `messages`, `macro_event_broker`, `macro_authorization`,
  `connection_gateway_client` and `kafka_util` (`realtime`).
- Used by: `memory`, `ai_tools`, `agent_trigger`, `complete_graph`,
  `agent_session`.

## Recipes

- Add a bot field or mutation: `src/domain/models.rs` → `src/domain/service.rs`
  → `src/outbound/pg_bots_repo.rs` → `src/inbound/axum_router.rs` → the event in
  `src/domain/events.rs`. A mutation that changes which bots are in a channel
  calls `announce_bot_membership` after commit.
- Add an AI tool over bots: `src/inbound/toolset.rs` (feature `ai_tools`).

## Checks

- `cargo test -p bots --features realtime` (`SQLX_OFFLINE` unset).

## Gotchas

- Agent create, update and patch persist `has_agent = true` atomically with the
  configuration; mention dispatch gates on it for every harness.
- `PATCH /agents/{id}` and the `ConfigureAgent` tool share `patch_agent`; `PUT`
  replaces the whole agent, ownership included.
- Create and update hold the chosen harness's row `FOR SHARE` and refuse a
  deleted one (`HarnessRemoved`), and refuse an agent teammate's computer
  (`AgentTeammateComputer`).
- Soft-deleting a harness unbinds its agents; a Macro computer's release deletes
  them through the trusted `HarnessAgentDeletion::delete_harness_agents`, which
  has no caller check and must never become a route.
- Token-minting routes (`POST /bots/{id}/tokens`,
  `POST /channels/{id}/bots/scoped`) refuse an agent's program
  (`macro_authorization::is_program_run`): the response carries the secret.
- Team admins may delete team agents; other team bots need the creator or the
  team owner.
- Kafka events key on the bare bot UUID. `bot.updated` describes the requested
  patch, not a snapshot: consumers that need state read the bot.
- A new surface or audience that shows a bot's name or picture must be added to
  `bot_audience`, or those viewers miss live updates.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
- Docs: [bots guide](../../docs/guides/bots.md), [README](README.md)
