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
source: enriched
---

# fix(preview): list SharePreview without a session and log MCP failures

[#7159](https://github.com/macro-inc/macro/pull/7159), merged 2026-09-28.

## Symptom

SharePreview did not appear during Cursor Cloud tool discovery.

## Root cause

The preview gateway required a session identity for `tools/list`, which runs before tools are called. Host handling could also reject the forwarded request, and failures had limited logging.

## Fix

The preview MCP handler lists SharePreview without a session while authenticating tool calls. It restores Host only from allowed sources and logs request rejection and upstream failures.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
