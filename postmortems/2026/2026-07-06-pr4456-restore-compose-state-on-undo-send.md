---
pr: 4456
title: "fix(email): restore compose state on undo send"
date: 2026-07-06
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/compose/Compose.tsx"
  - "js/app/packages/core/component/HoverCard.tsx"
  - "js/app/packages/core/component/RecipientSelector.tsx"
severity: user-facing
source: enriched
---

# fix(email): restore compose state on undo send

[#4456](https://github.com/macro-inc/macro/pull/4456), merged 2026-07-06.

## Symptom

Undoing send could reopen an empty composer. A send before autosave could also leave no draft snapshot to restore.

## Root cause

The split layout's `reattach()` dropped navigation params, including `draftID`. Compose could send before the debounce saved the draft.

## Fix

Pass `preserveParams: true` during undo's split replacement and save the draft before send. Restore signature visibility from snapshots and clear the affected thread cache on unmount. Guard recipient hover cards against synthetic pointer entry when selecting a recipient with Enter.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4178](https://github.com/macro-inc/macro/pull/4178): changed split reattachment to strip navigation parameters by default.
