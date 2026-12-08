---
pr: 11602
title: "fix(agents): accept native-stack connector apps without the hosted connector provider"
date: 2026-11-20
area: "agents"
crates:
  - "ai_tools"
  - "bots"
  - "document_storage_service"
paths:
  - "crates/ai_tools/src/mcp_app_catalog.rs"
  - "crates/ai_tools/src/mcp_app_catalog/test.rs"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/bots/src/domain/ports.rs"
  - "crates/bots/src/domain/service.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: "written"
---

# fix(agents): accept native-stack connector apps without the hosted connector provider

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#11602](https://github.com/macro-inc/macro/pull/11602), merged 2026-11-20.

## Symptom

Saving an agent with a specific native connector app could return HTTP 503 on a host without the hosted connector provider configuration.

## Root cause

The app catalog verified every selected slug against the hosted connector provider, including native connector overlays.

## Fix

Check the overlay catalog first in `mcp_app_catalog.rs` and verify remaining slugs through the hosted connector provider. Wire the overlay lookup into document storage and the ConfigureAgent tool.

## How it was found

_not recorded_

## Prevention

Add native overlay, missing provider and failed overlay read cases in `crates/ai_tools/src/mcp_app_catalog/test.rs`.

## Prior art

None found.
