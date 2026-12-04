---
pr: 9053
title: "fix(notifications): navigate to replies in open channel previews"
date: 2026-10-28
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/createPreviewSelectionGuard.test.tsx"
  - "apps/web/src/components/app/createPreviewSelectionGuard.ts"
  - "docs/agent-guide/home.md"
severity: user-facing
source: backfilled
---

# fix(notifications): navigate to replies in open channel previews

[#9053](https://github.com/macro-inc/macro/pull/9053), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Clicking a message or reply notification could show “Content already open” and leave the open channel at its previous location.

## Fix

- Focus the existing channel view and navigate to the notification’s message and thread.
- Preserve the source preview and passive history restoration.
- Add regression coverage and update the Home interaction guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/createPreviewSelectionGuard.test.tsx`

## Prior art

_not recorded_
