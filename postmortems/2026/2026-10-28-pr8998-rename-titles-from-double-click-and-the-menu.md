---
pr: 8998
title: "fix(databases): rename titles from double-click and the menu"
date: 2026-10-28
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitLabel.tsx"
  - "apps/web/src/features/block-database/views/database-page-actions.test.tsx"
  - "apps/web/src/features/database/components/database-title.test.tsx"
  - "apps/web/src/features/database/components/database-title.tsx"
  - "docs/agent-guide/databases.md"
severity: user-facing
source: backfilled
---

# fix(databases): rename titles from double-click and the menu

[#8998](https://github.com/macro-inc/macro/pull/8998), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Database titles ignored double-clicks, and evaluating the custom split title twice mounted two competing inline editors for the Rename callback.

MACRO-01a1792b-8abc-774f-b995-2e559bb179ca
MACRO-01a17f25-1d7f-7cac-bfa2-6895b85e0771

## Fix

- Render the resolved custom split title once so the menu targets the visible editor.
- Route title double-click and menu Rename through the same permission-checked inline editor, selecting the current name. Keep existing Enter/blur saves, Escape cancellation, and the database rename mutation.
- Keep touch renaming in Database actions; stop editor clicks from opening the surrounding header menu.
- Extend component coverage to mount the real split label with the title and menu, including delayed loading and single-editor registration. Document the rename interaction in the database walkthrough.
- Browser screenshots use the real header components with sample host adapters. Desktop and phone interaction proof uses local persistence; hosted-backend reload persistence was not verified because an authenticated dev session was unavailable.

Before double-click:



After double-click (current title selected in the inline editor):

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-database/views/database-page-actions.test.tsx`
- `apps/web/src/features/database/components/database-title.test.tsx`

## Prior art

_not recorded_
