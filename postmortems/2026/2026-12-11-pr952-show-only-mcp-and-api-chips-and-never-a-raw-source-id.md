---
pr: 952
title: "fix(integrations): show only MCP and API chips and never a raw source id"
date: 2026-12-11
area: "integrations"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/connections/badges.test.tsx"
  - "apps/web/src/features/settings/connections/connection-source.test.ts"
  - "apps/web/src/features/settings/connections/connection-source.tsx"
  - "apps/web/src/features/settings/connections/integration-items.tsx"
  - "apps/web/src/features/settings/connections/integrations-list.tsx"
severity: user-facing
source: written
---

# fix(integrations): show only MCP and API chips and never a raw source id

[#952](https://github.com/macro-inc/macro-internal/pull/952).

## Symptom

Settings > Integrations showed lowercase chips such as "native", "Beta",
"mcp" and "api" beside app names, so users saw an internal provider id.

## Root cause

`IntegrationKind` included `native`, which Macro's built-in rows (email,
GitHub, Granola, local agents) set and the row rendered verbatim, and rows
could pass a Beta badge into the same slot. `sourceName` also echoed an
unknown source's wire id.

## Fix

`IntegrationKind` is now only `mcp | api`, rendered as "MCP"/"API"; the
native kind and the name-adjacent badge prop are gone. `sourceName`, the
single source-to-name mapping, names an unknown source "Third party".

## How it was found

Product review of the Integrations list on dev.

## Prevention

Unit tests assert the chips are only MCP/API, a built-in row shows no
native or Beta text, and no raw source id reaches names, notices or hints.

## Prior art

None found.
