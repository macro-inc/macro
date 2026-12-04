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
source: enriched
---

# fix(macrod): connect before agent creation and preserve harness selection

[#6546](https://github.com/macro-inc/macro/pull/6546), merged 2026-09-18.

## Symptom

A newly paired daemon could time out loading models in the first agent creation dialog. A harness-list refresh could also visually reset the selected daemon.

## Root cause

The daemon opened its runtime connection only on an agent trigger, but the dialog needed model discovery before creating an agent. Native select options were rebuilt without binding selection per option.

## Fix

The daemon supervises its runtime connection from startup and reconnects after transport closure. `RuntimeConnection::closed` exposes that closure independently of the ACP peer, and `Agents.tsx` sets selection on each option.

## How it was found

_not recorded_

## Prevention

`crates/coding_agent_worker/src/daemon/test.rs` covers model probes before agent creation and cleanup on stop. `crates/agent_runtime_protocol/src/domain/connection/test.rs` checks closure with an idle ACP peer.

## Prior art

None found.
