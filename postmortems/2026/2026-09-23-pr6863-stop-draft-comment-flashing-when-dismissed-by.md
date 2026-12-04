---
pr: 6863
title: "fix(md): stop draft comment flashing when dismissed by clicking outside"
date: 2026-09-23
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/comments/MinimizedThreads.tsx"
  - "apps/web/src/lib/core/comments/Thread.test.tsx"
severity: user-facing
source: backfilled
---

# fix(md): stop draft comment flashing when dismissed by clicking outside

[#6863](https://github.com/macro-inc/macro/pull/6863), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In the narrow comment margin, a new inline comment's composer lives in a popover next to its minimized badge. When you click outside the composer, the popover closes right away. The draft thread and its highlight only went away later, when the editor's selection change cleared the active thread. That left one painted frame showing the yellow highlight and a "1" comment badge. Now the popover's close handler clears the active thread for a draft, so the draft is removed in the same tick the popover closes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/comments/Thread.test.tsx`

## Prior art

_not recorded_
