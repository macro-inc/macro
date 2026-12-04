---
pr: 3323
title: "fix(ui): text-selection"
date: 2026-05-18
area: "ui"
crates: []
paths:
  - "js/app/packages/app/index.css"
  - "js/app/packages/block-email/component/MessageList.tsx"
  - "js/app/packages/block-email/component/compose/Compose.tsx"
severity: user-facing
source: enriched
---

# fix(ui): text-selection

[#3323](https://github.com/macro-inc/macro/pull/3323), merged 2026-05-18.

## Symptom

Text in inputs, editable areas, or document content could become unselectable.

## Root cause

The universal `user-select` reset in `index.css` followed the text-selection exceptions and could override them.

## Fix

`index.css` moves the text-selection rule below the reset and removes custom scrollbar styles. `MessageList.tsx` uses the shared scrollbar hiding class.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
