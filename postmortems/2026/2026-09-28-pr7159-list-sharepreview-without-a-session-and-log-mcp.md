---
pr: 7159
title: "fix(preview): list SharePreview without a session and log MCP failures"
date: 2026-09-28
area: "preview"
crates:
  - "agent_egress"
  - "agent_preview"
  - "preview_gateway"
paths:
  - "crates/agent_egress/src/domain/service.rs"
  - "crates/agent_preview/src/inbound/toolset.rs"
  - "crates/agent_preview/src/inbound/toolset/test.rs"
  - "services/preview_gateway/src/adapters.rs"
  - "services/preview_gateway/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(preview): list SharePreview without a session and log MCP failures

[#7159](https://github.com/macro-inc/macro/pull/7159), merged 2026-09-28.

## Symptom

Cursor Cloud injects `macro-preview` as a second-hop MCP (`egress /mcp-preview` → preview gateway `/mcp`). Live tool discovery was failing the whole server, so `SharePreview` never showed up even though `macro` and `macro_internal` worked.

Two discovery breakers:

1. `tools/list` required a session identity. Cursor lists tools before calling one; `macro_internal` already lists without auth. A failed list made the namespace look broken.
2. Host/auth/upstream failures were silent. `macro_entrypoint` suppresses `rmcp` logs, and egress only debug-logged upstream status. `Router::nest("/preview")` can also drop `Host` after HTTP/2 `:authority`, which rmcp then rejects with 403.

The preview gateway itself may still be down (`bootstrap_pending`); that is a deploy issue, not a discovery-protocol one.

## Root cause

_not recorded_

## Fix

- List `SharePreview` without a session. `call_tool` still authenticates.
- Restore a dropped `Host` only from an allowed `x-forwarded-host` or URI authority. Loopback hosts are always on the allowlist (`preview-gateway` already matches `:8080` in rmcp).
- Warn on rejected MCP requests, unreadable/missing bearer, session lookup/owner failures, egress non-success upstreams, and control 429/413/408.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
