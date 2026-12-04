---
pr: 3061
title: "fix(ui): delete bracket"
date: 2026-05-05
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/EntityModal/MoveToProjectView.tsx"
  - "js/app/packages/block-email/component/CollapsedMessage.tsx"
  - "js/app/packages/core/component/BozzyBracket.tsx"
  - "js/app/packages/core/component/Message.tsx"
severity: user-facing
source: enriched
---

# fix(ui): delete bracket

[#3061](https://github.com/macro-inc/macro/pull/3061), merged 2026-05-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`MoveToProjectView.tsx`, `CollapsedMessage.tsx`, and `Message.tsx` replace the `BozzyBracket` wrappers with `div` elements. The patch deletes the unused `BozzyBracket.tsx` component.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
