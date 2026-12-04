---
pr: 13027
title: "fix(connectors): close only an agent teammate's account, and announce what went"
date: 2026-12-02
area: "connectors"
crates:
  - "agent_harness_service"
  - "connectors"
  - "team_agents"
paths:
  - "crates/connectors/AGENTS.md"
  - "crates/connectors/src/domain/models.rs"
  - "crates/connectors/src/domain/ports.rs"
  - "crates/connectors/src/domain/service.rs"
  - "crates/connectors/src/domain/service/test.rs"
  - "crates/connectors/src/domain/service/test/remove_all.rs"
  - "crates/connectors/src/fake/source.rs"
  - "crates/connectors/src/inbound/axum_router.rs"
  - "crates/connectors/src/inbound/axum_router/test.rs"
  - "crates/connectors/src/inbound/test_support.rs"
  - "crates/connectors/src/lib.rs"
  - "crates/connectors/src/outbound/github_link.rs"
  - "crates/connectors/src/outbound/hosted_connections.rs"
  - "crates/connectors/src/outbound/macro_connect/source.rs"
  - "crates/connectors/src/outbound/native/source.rs"
  - "crates/connectors/src/outbound/pipedream/source.rs"
  - "crates/team_agents/AGENTS.md"
  - "crates/team_agents/src/domain/service/removal.rs"
  - "services/agent_harness_service/AGENTS.md"
severity: user-facing
source: backfilled
---

# fix(connectors): close only an agent teammate's account, and announce what went

[#13027](https://github.com/macro-inc/macro/pull/13027), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Follow-up to #12928 from the pre-push audit (teammates only, no change for people):

- The internal "remove every connection of an account" route accepted any account, though it is only meant for agent teammates.
- If one connection failed to go, `integration_disconnected` was never sent for the ones that did.
- `Source::close` had a default, so a source never had to decide whether closing must revoke (CS-33).

## Fix

- **connectors:** `remove_all` takes an `AgentAccount`, which only wraps an `@agents.macro.invalid` id (any case). `DELETE /internal/connectors/user/{id}` answers 404 for a person's id, with nothing removed.
- **connectors:** `remove_all` answers `ClosedConnections { removed, failure }`. The route fires the removed hook for every connection that went, then answers the failure, so a partial failure still sends one `integration_disconnected` per removed connection and the retry finishes the rest.
- **connectors:** `Source::close` has no default. Native, the GitHub link and the fake implement it explicitly (closing is removing, and each says why). Pipedream and Connect keep their strict close.
- **connectors:** a best-effort revocation logs a fixed message with the grant kind as a field.
- **team_agents:** finishing a removal matches the agent domain in any case, as `macro_authorization` does. AGENTS.md now maps `service/removal.rs`.
- Docs: connectors and agent_harness_service AGENTS.md.

## How it was found

_not recorded_

## Prevention

- connectors: `remove_all` reports what went alongside a failure; `AgentAccount` accepts the agent domain in any case and refuses a person; the route answers 404 for a person's account with nothing removed and no hook fired.
- `cargo test -p connectors --features test-fakes`, `cargo test -p team_agents --features outbound,inbound`, clippy `-D warnings` (connectors, team_agents, authentication_service) and `cargo fmt --check` pass locally.

**Scope:** teammates only. A person's single-connection removal (`Source::remove`) is unchanged.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
