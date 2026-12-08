---
pr: 9163
title: "fix(mcp): hide LinkedIn from the connector catalog"
date: 2026-10-30
area: "mcp"
crates:
  - "src"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: "written"
---

# fix(mcp): hide LinkedIn from the connector catalog

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#9163](https://github.com/macro-inc/macro/pull/9163), merged 2026-10-30.

## Symptom

The connector catalog offered a connector whose available tools could not search people or read the feed.

## Root cause

Catalog search and direct retrieval could both return that app's entry.

## Fix

Apply the shared `offered_catalog_entry` filter and `HIDDEN_APP_SLUGS` in the retired connector’s `api.rs`. Both catalog search and direct lookup omit hidden entries.

## How it was found

_not recorded_

## Prevention

Added catalog filtering coverage in the retired connector’s `test.rs`.

## Prior art

None found.
