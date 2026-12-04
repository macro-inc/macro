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
source: enriched
---

# fix(md): stop draft comment flashing when dismissed by clicking outside

[#6863](https://github.com/macro-inc/macro/pull/6863), merged 2026-09-23.

## Symptom

Clicking outside a new comment's narrow-margin popover could flash its badge and
highlight after the composer closed.

## Root cause

`MinimizedThread` only toggled expansion on close. The active draft was cleared later by
an editor selection change.

## Fix

`apps/web/src/lib/core/comments/MinimizedThreads.tsx` clears the active thread on close
when the comment is a new, active draft. The badge and highlight disappear with the
popover.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/comments/Thread.test.tsx` adds coverage for draft dismissal.

## Prior art

None found.
