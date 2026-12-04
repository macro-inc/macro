# agent_api_keys

## What it is

Part of agents: an agent's own Anthropic or OpenAI API key. An in-memory
agent on an Anthropic or OpenAI model can have one; while it fits, every turn
of the agent runs on it instead of Macro's allowance. See the crate doc in
`core/src/lib.rs`.

## Start here

- `core/src/service.rs`: the policy — which agents take a key, the paid-plan
  check on save and on every turn, and `AgentKeys` for the chat runtime.
- `core/src/funding.rs`: `SessionFunding`, the only place that decides
  whether agent session work runs on the agent's key or is admitted against
  the owner's allowance: `admit` (harness: opening a session, accepting a
  turn), `fund_turn` (in-memory runtime: each turn, and its summaries), and
  `key_provider` (the models a session offers). A turn needs the
  `TurnFunding` only `fund_turn` makes.
- `core/src/models.rs`: `ModelProvider`, `ProviderApiKey` (prefix rules),
  `KeyedAgent` (the agent a caller authorized).
- `outbound/src/pg.rs`: `agent_api_keys`, joined to `bots` and
  `agent_configs` so a turn sees the agent as configured now.
- `outbound/src/plans.rs`: `KeyPlans` over ai_billing's entitlements.

## Scope

- Owns: `agent_api_keys`.
- Not here: who may change an agent → `crates/agents/bots` (`BotService`); routing a
  turn's model calls on a key → `crates/ai/agent_loop` (`AgentLoop::with_provider_api_key`);
  running a funded turn → `crates/agents/agent_inmem`.

## Boundaries

- Depends on: `cursor_api_key` (the `KmsCiphertexts` seam and its CMK),
  `ai_billing` (plans).
- Used by: `authentication_service` (save/remove routes, encrypts),
  `agent_harness_service` (decrypt-only, for turns; composes one
  `SessionFunding` for `agent_harness` and `agent_inmem`).

## Checks

- `cargo test -p agent_api_keys_core --lib` (`SQLX_OFFLINE` unset).
- `cargo test -p agent_api_keys_outbound --lib` (`SQLX_OFFLINE` unset; verified owned test database required).

## Gotchas

- Never cache a decrypted key or a plan answer across turns: `usable_key` is
  called per turn. A turn's background summaries run on that turn's
  `TurnFunding`, so they may finish on its key shortly after it ends.
- A key counts only while the agent is in-memory, its model's provider is the
  key's, and its owner's plan includes keys. Otherwise the agent runs on Macro
  usage and the key stays stored (shown and removable).
- Admit agent session work only through `SessionFunding`. ast-grep
  `rust-agent-session-funding-admits` refuses `admit(user,
  AiFeature::AgentSession | NonBillableAgentSession)` anywhere else, and
  `rust-agent-session-runtimes-hold-no-admission` refuses an
  `AiAdmissionService` in the harness's domain (bar mode and repository
  choice) or `agent_inmem`. `rust-session-funding-built-by-hosts` lets only
  `agent_harness_service`'s composition root and tests call
  `SessionFunding::new`; the harness and runtime start from
  `SessionFunding::unconfigured()`, which funds nothing.
  A key that can't be read is a retryable failure at both gates, never a
  fallback to the allowance.
- Prefixes are enforced twice: `ProviderApiKey::parse` and the
  `agent_api_keys_key_prefix` check. Change both together.
- Bots are soft-deleted, so the `ON DELETE CASCADE` rarely fires; `stored`
  ignores deleted agents.
- Deleting a key does not revoke it at the provider.

## Related

- Rules: `.agents/rules/rust/security.md`, `.agents/rules/rust/db.md`
