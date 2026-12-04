---
pr: 8750
title: "fix(mentions): close the phone @ menu on one Escape or Android Back"
date: 2026-10-24
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
severity: user-facing
source: backfilled
---

# fix(mentions): close the phone @ menu on one Escape or Android Back

[#8750](https://github.com/macro-inc/macro/pull/8750), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On phones the composer's @ menu opens straight into its full list, and Escape there meant "back to the grouped view", a view phones never show: the first Escape left the menu open in an intermediate grouped state and only a second one closed it. Android Back sends that same Escape, so Back didn't close the menu either. On phones Escape (and so Back) now closes the menu at once and ArrowLeft no longer leaves the full list; desktop keeps backing out of a category's full list before closing, like before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx`

## Prior art

_not recorded_
