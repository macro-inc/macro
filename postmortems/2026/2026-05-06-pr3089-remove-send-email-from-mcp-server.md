---
pr: 3089
title: "fix(ai): remove send email from mcp server"
date: 2026-05-06
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/ai_tools/src/lib.rs"
  - "rust/cloud-storage/email/src/inbound/toolset/mod.rs"
  - "rust/cloud-storage/mcp_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(ai): remove send email from mcp server

[#3089](https://github.com/macro-inc/macro/pull/3089), merged 2026-05-06.

## Symptom

The MCP server exposed `SendEmail`.

## Root cause

`mcp_service` used the shared toolset, whose email tools included `SendEmail`.

## Fix

`ai_tools/src/lib.rs` builds a server-specific `mcp_tools` set using `email::inbound::toolset::mcp_toolset`. `mcp_service/src/main.rs` selects that toolset, which omits `SendEmail`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2443](https://github.com/macro-inc/macro/pull/2443): Earlier fix to the MCP integration.
