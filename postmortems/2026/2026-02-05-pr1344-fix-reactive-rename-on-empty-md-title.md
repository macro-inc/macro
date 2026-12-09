---
pr: 1344
title: "fix(md): fix reactive rename on empty md title"
date: 2026-02-05
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/component/TitleEditor.tsx"
  - "js/app/packages/block-md/signal/save.ts"
  - "js/app/packages/macro-entity/src/queries/rename.ts"
  - "js/app/packages/queries/history/history.ts"
  - "js/app/packages/queries/history/transforms.ts"
severity: user-facing
source: enriched
---

# fix(md): fix reactive rename on empty md title

[#1344](https://github.com/macro-inc/macro/pull/1344), merged 2026-02-05.

## Symptom

Renaming an empty Markdown title failed to update the name reactively.

## Root cause

`useSaveMarkdownDocument` in `block-md/signal/save.ts` used the generic `renameItem` path without the prior entity name.

## Fix

`TitleEditor.tsx` reads the previous name and passes it to `renameMarkdownDocument`. `save.ts` invokes `createRenameDssEntityMutation` with the old entity name and the new title.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
