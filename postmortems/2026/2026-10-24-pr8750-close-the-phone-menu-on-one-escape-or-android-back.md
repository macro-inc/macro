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
source: enriched
---

# fix(mentions): close the phone @ menu on one Escape or Android Back

[#8750](https://github.com/macro-inc/macro/pull/8750), merged 2026-10-24.

## Symptom

Escape or Android Back took two presses to close the phone mention menu.

## Root cause

`MentionsMenuInner` treated Escape in the full list as a request to return to grouped results even on phones, where that view was unavailable.

## Fix

`MentionsMenu.tsx` permits backing out of the full list only on desktop. Escape closes the phone menu immediately, and ArrowLeft keeps it in the full list.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx` verifies one-press dismissal on phones.

## Prior art

None found.
