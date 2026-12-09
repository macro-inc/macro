---
pr: 525
title: "fix(tasks): goto task block from ItemPreview.tsx"
date: 2025-12-10
area: "tasks"
crates: []
paths:
  - "js/app/packages/core/component/ForwardToChannel.tsx"
  - "js/app/packages/core/component/ItemPreview.tsx"
severity: user-facing
source: enriched
---

# fix(tasks): goto task block from ItemPreview.tsx

[#525](https://github.com/macro-inc/macro/pull/525), merged 2025-12-10.

## Symptom

Opening a task document from an item preview did not route to the task block.

## Root cause

In `core/component/ItemPreview.tsx`, preview navigation chose a block from the generic file or item type and ignored the document subtype.

## Fix

Prefer the document subtype when opening a full or inline preview. In `ForwardToChannel.tsx`, derive the forwarded entity type from the block alias.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
