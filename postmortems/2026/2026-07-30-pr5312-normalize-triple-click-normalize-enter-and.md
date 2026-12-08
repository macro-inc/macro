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
source: enriched
---

# fix(md): normalize triple click, normalize enter and headings

[#5312](https://github.com/macro-inc/macro/pull/5312), merged 2026-07-30.

## Symptom

Triple-click selection and Enter at the start of headings behaved inconsistently in Markdown editing.

## Root cause

The classic Lexical plugin registration did not wire triple-click selection normalization. `normalizeEnterPlugin.ts` lacked a start-of-nonempty-heading case.

## Fix

`pluginManager.ts` registers `normalizeTripleClickPlugin` to normalize the selection. The Enter plugin inserts a paragraph above a nonempty heading when the caret is at its start and lets an empty heading use the default conversion.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/plugins/normalize-triple-click/normalizeTripleClickPlugin.test.ts` adds coverage for triple-click normalization.

## Prior art

None found.
