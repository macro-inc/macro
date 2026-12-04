---
pr: 4458
title: "fix(md): fix mention->card node split, fix list number merge"
date: 2026-07-02
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/ThemeMention.tsx"
  - "js/app/packages/theme/components/ThemeChips.tsx"
  - "js/lexical-core/nodes/DocumentCardNode.ts"
  - "js/lexical-core/tests/document-card-conversion.test.ts"
  - "js/lexical-core/tests/list-transformers.test.ts"
  - "js/lexical-core/transformers/customTransformers.ts"
severity: user-facing
source: backfilled
---

# fix(md): fix mention->card node split, fix list number merge

[#4458](https://github.com/macro-inc/macro/pull/4458), merged 2026-07-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **unbrick theme mentions**
- **fix card view split**
- **fix(md): fix mention->card node split, fix list number merge**

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/lexical-core/tests/document-card-conversion.test.ts`
- `js/lexical-core/tests/list-transformers.test.ts`

## Prior art

_not recorded_
