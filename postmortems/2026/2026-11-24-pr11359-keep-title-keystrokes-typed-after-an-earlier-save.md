---
pr: 11359
title: "fix(block-md): keep title keystrokes typed after an earlier save"
date: 2026-11-24
area: "block-md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/TitleEditor.test.tsx"
  - "apps/web/src/features/block-md/component/TitleEditor.tsx"
  - "apps/web/src/features/entity/queries/rename.test.tsx"
  - "apps/web/src/features/entity/queries/rename.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(block-md): keep title keystrokes typed after an earlier save

[#11359](https://github.com/macro-inc/macro/pull/11359), merged 2026-11-24.

## Symptom

Typing a document title and pressing Enter could lose its final characters after an earlier partial save.

## Root cause

`TitleEditor` copied a republished saved name over local pending input. Its one-shot guard could be consumed by an unrelated preview update.

## Fix

Compare persisted names by value and apply them only when the editor has no pending or in-flight edits. Serialize rename mutations per document so earlier saves cannot finish after later ones.

## How it was found

_not recorded_

## Prevention

Updated `block-md/component/TitleEditor.test.tsx` and `entity/queries/rename.test.tsx`.

## Prior art

None found.
