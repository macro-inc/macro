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
source: backfilled
---

# fix(email): restore compose state on undo send

[#4456](https://github.com/macro-inc/macro/pull/4456), merged 2026-07-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Undo send from the composer opened a blank compose view instead of restoring the message. Root cause: `reattach()` in the split layout strips navigation `params` by default (since #4178), so the remounted composer never received its `draftID` and the undo snapshot never matched.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
