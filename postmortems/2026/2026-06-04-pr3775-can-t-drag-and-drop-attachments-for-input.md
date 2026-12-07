---
pr: 3775
title: "fix(home): can't drag and drop attachments for input"
date: 2026-06-04
area: "home"
crates: []
paths:
  - "js/app/packages/app/component/home/home.tsx"
severity: user-facing
source: enriched
---

# fix(home): can't drag and drop attachments for input

[#3775](https://github.com/macro-inc/macro/pull/3775), merged 2026-06-04.

## Symptom

Attachments could not be dropped onto the home chat input.

## Root cause

`Home` rendered `HomeContent` without a `DragDropWrapper`, and the input provider was nested inside the input component.

## Fix

Move `ChatInputProvider` up to `Home` and wrap `HomeContent` with `DragDropWrapper`. The drop handler can now access the input context.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
