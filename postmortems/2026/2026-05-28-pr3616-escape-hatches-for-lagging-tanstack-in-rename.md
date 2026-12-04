---
pr: 3616
title: "fix(md): escape hatches for lagging tanstack in rename mutation from title editor"
date: 2026-05-28
area: "md"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/components/SplitLabel.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitToolbar.tsx"
  - "js/app/packages/block-md/component/Block.tsx"
  - "js/app/packages/block-md/component/MarkdownNameProvider.tsx"
  - "js/app/packages/block-md/component/TitleEditor.tsx"
  - "js/app/packages/block-md/component/TopBar.tsx"
  - "js/app/packages/block-md/signal/save.ts"
severity: user-facing
source: enriched
---

# fix(md): escape hatches for lagging tanstack in rename mutation from title editor

[#3616](https://github.com/macro-inc/macro/pull/3616), merged 2026-05-28.

## Symptom

After a markdown rename, the split label and title UI could lag behind the title editor.

## Root cause

The title rename relied on the query-backed document name propagating before other parts of the markdown block reflected the new name.

## Fix

Add `MarkdownNameProvider` to expose optimistic and persisted names and update the optimistic name from `TitleEditor.tsx`. Pass the markdown display name into `BlockItemSplitLabel` and use it for the panel handle and visible label.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1344](https://github.com/macro-inc/macro/pull/1344): addressed reactive title updates when renaming an empty markdown document.
