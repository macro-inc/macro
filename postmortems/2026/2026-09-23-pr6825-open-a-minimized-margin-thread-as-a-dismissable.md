---
pr: 6825
title: "fix(comments): open a minimized margin thread as a dismissable popover"
date: 2026-09-23
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/comments/MinimizedThreads.tsx"
  - "apps/web/src/lib/core/comments/Thread.test.tsx"
  - "apps/web/src/lib/core/comments/Thread.tsx"
severity: user-facing
source: enriched
---

# fix(comments): open a minimized margin thread as a dismissable popover

[#6825](https://github.com/macro-inc/macro/pull/6825), merged 2026-09-23.

## Symptom

Confirming deletion of a comment in a narrow document closed the expanded thread without deleting the comment.

## Root cause

`MinimizedThreads.tsx` treated the body-portaled confirmation dialog as outside the card. Its document `mousedown` handler unmounted the thread and mutation before the confirm click.

## Fix

Render the expanded card as an anchored Kobalte `Popover`. Its nested dismissable layers keep the thread mounted while interacting with dialogs and menus opened from it.

## How it was found

_not recorded_

## Prevention

`Thread.test.tsx` verifies that a dialog opened by an expanded minimized comment keeps the thread mounted.

## Prior art

None found.
