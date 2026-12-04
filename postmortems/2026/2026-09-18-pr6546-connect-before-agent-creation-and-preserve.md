---
pr: 6546
title: "fix(macrod): connect before agent creation and preserve harness selection"
date: 2026-09-18
area: "macrod"
crates:
  - "agent_runtime_protocol"
  - "coding_agent_worker"
  - "web"
paths:
  - "apps/web/src/features/settings/Agents.test.tsx"
  - "apps/web/src/features/settings/Agents.tsx"
  - "crates/agent_runtime_protocol/src/domain/connection.rs"
  - "crates/agent_runtime_protocol/src/domain/connection/test.rs"
  - "crates/coding_agent_worker/Cargo.toml"
  - "crates/coding_agent_worker/config.example.toml"
  - "crates/coding_agent_worker/src/config.rs"
  - "crates/coding_agent_worker/src/daemon.rs"
  - "crates/coding_agent_worker/src/daemon/test.rs"
  - "crates/coding_agent_worker/src/daemon/test_acp.py"
  - "crates/coding_agent_worker/src/harness.rs"
  - "crates/coding_agent_worker/src/main.rs"
  - "crates/coding_agent_worker/src/runtime.rs"
  - "crates/coding_agent_worker/src/runtime/test.rs"
  - "crates/coding_agent_worker/src/tui/ui/pages/overview.rs"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(macrod): connect before agent creation and preserve harness selection

[#6546](https://github.com/macro-inc/macro/pull/6546), merged 2026-09-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A newly paired macrod could not create its first agent: the agent dialog needs model discovery, but the daemon only opened its runtime connection after an agent trigger. Model loading consequently timed out. Separately, refreshing the registered harness list rebuilt the native select options and visually reset a selected macrod to In-memory.

- Connect and start the ACP bridge when the paired daemon starts, independently of bound agents or SSE delivery. Keep reconnecting with capped backoff, stop on permanent gateway refusal or invalid connection configuration, and bound prompt waits for readiness.
- Own the connection supervisor for the daemon's lifetime. Observe transport closure directly so idle ACP processes cannot hold up reconnection; cancel the connection and process when stopping or re-pairing.
- Bind selection on each harness option so refreshed options preserve the chosen runtime, including a saved Claude harness whose model discovery is unavailable. Update setup/status documentation and add regression coverage.

Validation:
- `cargo test -p coding_agent_worker`: 58 passed, with SQLX_OFFLINE unset and an isolated migrated local test database.
- `cargo test -p agent_runtime_protocol`: 41 passed.
- `bun run test src/features/settings/Agents.test.tsx`: 31 passed.
- `bun run type-check` and `nix develop --command just check`: passed (existing complexity/dead-code warnings only).
- Chromium with mocked harness/model responses: selection survived two real 15-second harness-list polls.
- Real local-stack verification on `saucy-monster`, using the optimized macrod binary built from 89d9a3839 and the installed Codex ACP adapter: paired through the browser, observed the runtime connected with zero bound agents, received HTTP 200 with five Codex models before any trigger, created a private agent, and read back its macrod harness ID and `gpt-6-astra` model from the storage API. Harness/model selection survived two real refresh cycles.
- Local setup needed environment workarounds: launch the stack directly inside Nix, prepare/run Vite separately because the launcher login shell dropped `just` from PATH, supply unused Pipedream placeholders for `--no-doppler`, and stop the optional MCP service whose Google identity provider was absent. No production daemon was replaced. Coding-task execution and connected-app tools were not part of this verification.

The daemon behavior requires an updated macrod binary. Authentication and business policy remain in their existing domain services; these Rust changes concern connection lifecycle and daemon wiring.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/Agents.test.tsx`
- `crates/coding_agent_worker/src/daemon/test_acp.py`

## Prior art

_not recorded_
