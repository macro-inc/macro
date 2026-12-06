# agent_api_keys

Role model for `pattern-encrypted-db`; keep it exemplary, change the skill when you change the shape.

An in-memory agent's own Anthropic or OpenAI API key: while it fits, every turn runs on it
instead of Macro's allowance (crate doc in `src/lib.rs`). Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Scope

- `core/src/funding.rs`: `SessionFunding` alone decides whether agent session work runs
  on the agent's key or is admitted against the owner's allowance: `admit` (harness:
  opening a session, accepting a turn), `fund_turn` (in-memory runtime: each turn and its
  summaries), `key_provider` (the models a session offers). A turn needs the
  `TurnFunding` only `fund_turn` makes.
- Owns `agent_api_keys`. Not here: who may change an agent → `crates/ai/cloud_agents/bots`; routing a
  turn's model calls on a key → `crates/ai/primitives/agent_loop` (`AgentLoop::with_provider_api_key`).
- `authentication_service` saves and encrypts; `agent_harness_service` only decrypts, and
  composes one `SessionFunding` for `agent_harness` and `agent_inmem`.
- Keys are sealed with `macro_kms` (`DirectCipher`, purpose `agent-api-key`, the Cursor
  key's CMK). `src/outbound/kms.rs` and `src/outbound/pg.rs` are the model for CS-72: keep
  them exemplary, and change CS-72 when you change their shape.

## Checks

- `cargo test -p agent_api_keys_core -p agent_api_keys_outbound` (`SQLX_OFFLINE` unset).

## Gotchas

- Never cache a decrypted key or a plan answer across turns: `usable_key` is called per
  turn. A turn's background summaries run on that turn's `TurnFunding`, so they may finish
  on its key shortly after it ends.
- A key counts only while the agent is in-memory, its model's provider is the key's, and
  its owner's plan includes keys. Otherwise the agent runs on Macro usage and the key stays
  stored (shown and removable).
- Admit agent session work only through `SessionFunding` (ast-grep
  `rust-agent-session-funding-admits`, `rust-agent-session-runtimes-hold-no-admission`,
  `rust-session-funding-built-by-hosts`). Only `agent_harness_service`'s composition root
  and tests call `SessionFunding::new`; the harness and runtime start from
  `SessionFunding::unconfigured()`, which funds nothing.
- A key that can't be read is a retryable failure at both gates, never a fallback to the
  allowance.
- Prefixes are enforced twice: `ProviderApiKey::parse` and the `agent_api_keys_key_prefix`
  check. Change both together.
- Bots are soft-deleted, so the `ON DELETE CASCADE` rarely fires; `stored` ignores deleted
  agents.
- Deleting a key does not revoke it at the provider.

Rules: `.agents/rules/rust/security.md`, `.agents/rules/rust/db.md`.
