# agent_api_keys_core

## What it is

Agent-owned model keys: provider/key models, repository/cipher/plan ports,
and the policy for storing a key and selecting it for each turn. The facade
re-exports this crate as `agent_api_keys::domain`.

## Start here

- `src/models.rs`: provider prefix validation, authorized agent and key types.
- `src/ports.rs`: `AgentKeys`, `AgentKeyRepo`, `AgentKeyCipher` and `KeyPlans`.
- `src/service.rs`: save and per-turn provider/owner/paid-plan policy.

## Boundaries

- No SQL, KMS client or transport implementation; adapters implement the ports.
- Used by the outbound crate, facade and callers needing the pure key contract.

## Checks

- `cargo test -p agent_api_keys_core --lib` (`SQLX_OFFLINE` unset).
