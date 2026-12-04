---
pr: 7164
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

[#7164](https://github.com/macro-inc/macro/pull/7164), merged 2026-09-28.

## Symptom

Live agent previews landed on `main` in #6629. Cursor Cloud still fails live discovery for `macro-preview`, so `SharePreview` never appears.

`tools/list` required a session identity. Cursor lists tools before calling one; `macro_internal` already lists without auth. A failed list makes the whole server look broken.

Host/auth/upstream failures were also silent. `macro_entrypoint` suppresses `rmcp` logs, and egress only debug-logged upstream status. Nesting `/mcp` under `/preview` can drop `Host` after HTTP/2 `:authority`, which rmcp rejects with 403.

The earlier #7159 applied this same fix to the stale `wolf/agent-live-previews` branch after #6629 had already merged. This PR is that commit on current `main`.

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
