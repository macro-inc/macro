---
pr: 2782
title: "fix(tasks): various task routing bugs"
date: 2026-04-23
area: "tasks"
crates: []
paths:
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
  - "js/app/packages/core/component/DocumentPreview.tsx"
  - "js/app/packages/entity/src/extractors-notification/mobile-notification-stacks.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-stacks.tsx"
  - "js/app/packages/notifications/notification-navigation.ts"
severity: user-facing
source: enriched
---

# fix(tasks): various task routing bugs

[#2782](https://github.com/macro-inc/macro/pull/2782), merged 2026-04-23.

## Symptom

Opening a task from a preview or notification could route to the Markdown editor.

## Root cause

The affected paths derived the block from the file type alone, omitting the document subtype.

## Fix

`MarkdownEditor.tsx`, `DocumentPreview.tsx`, and notification navigation use item-aware block selection. The notification stacks pass entity data so a task can resolve to the task block alias.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
