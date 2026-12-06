# bots

The bot entity (models, persistence, user or team ownership, HTTP and AI-tool
adapters) and the `bot.created` / `bot.updated` / `bot.deleted` events on the
`macro.bots` topic (wire schema in [README](README.md)). `core/src/profile_fanout.rs`
(feature `realtime`, run by DSS) pushes a changed profile as `bot_profile_changed`.
Sessions and channel triggers live in `crates/ai/sessions/agent_session` and
`crates/comms/channel_bots`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p bots_core -p bots_inbound -p bots_outbound --features realtime` (`SQLX_OFFLINE` unset).

## Gotchas

- Agent create, update and patch persist `has_agent = true` atomically with the
  configuration; mention dispatch gates on it for every harness.
- `PATCH /agents/{id}` and the `ConfigureAgent` tool share `patch_agent`; `PUT`
  replaces the whole agent, ownership included.
- Create and update hold the chosen harness's row `FOR SHARE` and refuse a
  deleted one (`HarnessRemoved`) or an agent teammate's computer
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
- A mutation that changes which bots are in a channel calls
  `announce_bot_membership` after commit.
- A new surface or audience that shows a bot's name or picture must be added to
  `bot_audience`, or those viewers miss live updates.
- Channel webhook message contention returns 503 with `Retry-After: 1` and a safe retry message; other message repository errors a safe 500. Causes stay in server diagnostics.

Docs: [bots guide](../../../../docs/guides/bots.md).
