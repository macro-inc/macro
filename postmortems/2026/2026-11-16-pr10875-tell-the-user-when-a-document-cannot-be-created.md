---
pr: 10875
title: "fix(desktop): tell the user when a document cannot be created from the Create menu"
date: 2026-11-16
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/Launcher.test.tsx"
  - "apps/web/src/features/command/Launcher.tsx"
  - "apps/web/src/lib/i18n/locales/en/create.ts"
severity: user-facing
source: enriched
---

# fix(desktop): tell the user when a document cannot be created from the Create menu

[#10875](https://github.com/macro-inc/macro/pull/10875), merged 2026-11-16.

## Symptom

Failed document, snippet, canvas, or code creation closed the loading pane without notifying the user.

## Root cause

The launcher creation branches returned an empty ID or error without showing feedback.

## Fix

Handle each failure in `features/command/Launcher.tsx` and show an entity-specific localized failure toast. Preserve the existing loading-pane cleanup.

## How it was found

A user report was reproduced in Launcher regression tests before the change.

## Prevention

`features/command/Launcher.test.tsx` simulates failures for all four actions and checks the toast and cleanup.

## Prior art

None found.
