---
pr: 4926
title: "fix(splits): deliver one-shot content params on fresh forward navigation"
date: 2026-07-16
area: "splits"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/PreviewPanel.tsx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutManager.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/BlockLink.tsx"
severity: user-facing
source: backfilled
---

# fix(splits): deliver one-shot content params on fresh forward navigation

[#4926](https://github.com/macro-inc/macro/pull/4926), merged 2026-07-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Same-split navigation (`openWithSplit` → `replace()` → `reattach()`) stripped one-shot `content.params` before mount, so a channel target mounted targetless, fetched the latest page (visible flash + bottom scroll), then re-fetched with `load_around_message_id`. `reattach()` now delivers params on genuine forward navigations and still strips them on history-driven reattaches (back/forward, removeFromHistory, reset), fixing all same-split deep links (channel targets, email message ids, call transcripts, pdf locations).

The preview panel had the same bug through its own mount path (`createBlockInstance` without params + post-mount re-target), so channel previews now also mount with their target params, sampled untracked so notification churn can't remount the block.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/layoutManager.test.ts`

## Prior art

_not recorded_
