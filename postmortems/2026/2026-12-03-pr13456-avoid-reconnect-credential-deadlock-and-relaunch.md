---
pr: 13456
title: "fix(macrod): avoid reconnect credential deadlock and relaunch bugs"
date: 2026-12-03
area: "macrod"
crates:
  - "agent_harness"
  - "agent_session"
  - "coding_agent_worker"
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/StaleRuntimeCredentialNotice.tsx"
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/test/runtime_credential.rs"
  - "crates/agent_harness/src/testing/helpers/agent.rs"
  - "crates/agent_session/src/domain/connection.rs"
  - "crates/agent_session/src/domain/connection/test.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/testing.rs"
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/credential.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/credential/test.rs"
severity: user-facing
source: backfilled
---

# fix(macrod): avoid reconnect credential deadlock and relaunch bugs

[#13456](https://github.com/macro-inc/macro/pull/13456), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Follow-up fixes for issues found in PR #12585 (`fix(macrod): keep running sessions' Macro access across reconnects`):

1. **Handshake deadlock & race on fresh connections:** `deliver.rs::reconnect()` called `runtimes.bind()` before `external_egress()`, while `attach_session()` ran after it. On a new connection where `session/list` had not yet finished `initialize` (such as a prompt racing a reconnect, or waking a hibernated Macro computer), the unattached `RuntimeAttachment` claimed `HandshakeStatus::InFlight` while `session_credential()` waited on that same handshake — stalling for the 5 s `SESSION_CREDENTIAL_TIMEOUT` and rotating the egress token. `RuntimeConnection::initialized()` also returned early when `runtime_ready` became `true` while `handshake` was still `Pending`, silently skipping `_session/credential`.
2. **`macrod` relaunch bugs:** `refresh_stale_credential()` held `tracing::Span::enter()` across `.await` points, did not pass the prompt `CancellationToken` into `exited()` (delaying Stop up to 15 s), omitted copying `Live::turn` onto the restarted `Live`, left `Live::seen_alive = true` after sending `/exit` (so a cancelled or failed relaunch could trigger a bogus `_session/closed` and auto-archive), could exit an agent with no resumable `native_id`, and logged agents with `unknown` status (such as Codex under `herdr-core`) as busy.
3. **Web layout:** `StaleRuntimeCredentialNotice` always mounted an empty flex child inside `flex-col gap-2` containers, adding an extra 8 px gap above the composer on non-stale sessions, and left `data-runtime-credential-stale` on the outer wrapper even when `stale` was false.
4. **Test/prod repo mismatch:** `InMemoryAgentSessionRepo::set_runtime_credential_stale` errored with `NotFound` for a missing session while `PgAgentSessionRepo` returned `Ok(false)`.

## Fix

```
deliver.rs::reconnect (external session)
  1. session.acp_session_id -> runtimes.session_credential(bot, acp)
       └─ RuntimeConnection::ensure_initialized()
            waits for runtime_ready; claims & runs initialize if Pending,
            or waits for InFlight -> ReadyWithContext
       └─ if capability advertised -> _session/credential
  2. runtimes.bind(bot, session_id)
       └─ handshake is already ReadyWithContext for live runtimes;
          offline runtimes return None without touching egress_token_hash;
          hibernated computers wake here with no 5 s stall
  3. external_egress(session, presented) -> restore or provision
  4. sessions.attach_session(...)
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
