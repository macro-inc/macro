---
pr: 5312
title: "fix(md): normalize triple click, normalize enter and headings"
date: 2026-07-30
area: "md"
crates:
  - "web"
paths:
  - "apps/web/biome.jsonc"
  - "apps/web/src/features/entity/tests/buildEntityData.test.ts"
  - "apps/web/src/features/settings/teamMemberPermissions.test.ts"
  - "apps/web/src/lib/analytics/planProperties.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/searchHighlight.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/index.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/normalize-enter/normalizeEnterPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/normalize-triple-click/index.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/normalize-triple-click/normalizeTripleClickPlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/normalize-triple-click/normalizeTripleClickPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/pluginManager.ts"
  - "apps/web/src/lib/queries/channel/tests/channel-messages.test.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts"
severity: user-facing
source: backfilled
---

# fix(md): normalize triple click, normalize enter and headings

[#5312](https://github.com/macro-inc/macro/pull/5312), merged 2026-07-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/tests/buildEntityData.test.ts`
- `apps/web/src/features/settings/teamMemberPermissions.test.ts`
- `apps/web/src/lib/analytics/planProperties.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/normalize-triple-click/normalizeTripleClickPlugin.test.ts`
- `apps/web/src/lib/queries/channel/tests/channel-messages.test.ts`
- `apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts`

## Prior art

_not recorded_
