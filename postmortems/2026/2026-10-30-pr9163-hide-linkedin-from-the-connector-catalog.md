---
pr: 9163
title: "fix(mcp): hide LinkedIn from the connector catalog"
date: 2026-10-30
area: "mcp"
crates:
  - "pipedream_mcp"
  - "src"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/pipedream_mcp/AGENTS.md"
  - "crates/pipedream_mcp/src/domain/ports.rs"
  - "crates/pipedream_mcp/src/domain/service/discovery.rs"
  - "crates/pipedream_mcp/src/outbound/api.rs"
  - "crates/pipedream_mcp/src/outbound/api/test.rs"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(mcp): hide LinkedIn from the connector catalog

[#9163](https://github.com/macro-inc/macro/pull/9163), merged 2026-10-30.

## Symptom

The connector catalog offered a connector whose available tools could not search people or read the feed.

## Root cause

Catalog search and direct retrieval could both return that app's entry.

## Fix

Apply the shared `offered_catalog_entry` filter and `HIDDEN_APP_SLUGS` in `pipedream_mcp/src/outbound/api.rs`. Both catalog search and direct lookup omit hidden entries.

## How it was found

_not recorded_

## Prevention

Added catalog filtering coverage in `pipedream_mcp/src/outbound/api/test.rs`.

## Prior art

None found.
