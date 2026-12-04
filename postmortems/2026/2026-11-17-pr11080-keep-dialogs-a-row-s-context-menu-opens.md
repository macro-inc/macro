---
pr: 11080
title: "fix(soup): keep dialogs a row's context menu opens"
date: 2026-11-17
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/soup/SoupEntityActionsMenu.tsx"
  - "apps/web/src/features/soup/SoupEntityContextMenu.test.tsx"
severity: user-facing
source: enriched
---

# fix(soup): keep dialogs a row's context menu opens

[#11080](https://github.com/macro-inc/macro/pull/11080), merged 2026-11-17.

## Symptom

Choosing Share, Remind me, or Move to folder from a row context menu opened a dialog that closed immediately.

## Root cause

After the action settled, the row menu dispatched a synthetic Escape. By then the new dialog could be the top dismissal layer.

## Fix

`SoupEntityActionsMenu.tsx` lets Kobalte close plain and mute menu actions. It reserves the explicit completion callback for embedded pickers that keep the menu open.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/soup/SoupEntityContextMenu.test.tsx` verifies dialogs remain open and late actions do not dismiss a reopened menu.

## Prior art

None found.
