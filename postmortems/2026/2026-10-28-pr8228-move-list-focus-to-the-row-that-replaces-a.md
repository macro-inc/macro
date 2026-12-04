---
pr: 8228
title: "fix(email): move list focus to the row that replaces a removed one"
date: 2026-10-28
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/components/list/create-list-controller.test.ts"
  - "apps/web/src/components/list/create-list-controller.ts"
  - "apps/web/src/components/list/types.ts"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): move list focus to the row that replaces a removed one

[#8228](https://github.com/macro-inc/macro/pull/8228), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

When the focused row left the list without a local `e` (archived from its open thread by a reply, or on another device), the list dropped the focus key and jumped to the first row. Closing a thread lost the list's place: it opens the list as a new history entry with no saved state, so a list scrolled 1500 px came back at 0.

## Fix

- **Successor focus:** the list controller gains a `successor` restore fallback.
  - Focus moves to the nearest surviving neighbour of the removed row, later rows first.
  - It skips rows a cursor cannot sit on, such as a load-more row.
  - If no neighbour survives while rows are still arriving, it keeps the key.
- **Return to the same place:** the email list keeps its virtualizer layout, scroll offset and focus key per split.
  - When a thread closes, the list comes back exactly where it was.
  - It scrolls only if j/k in the thread moved focus to a row that is now off screen. The check counts the touch layout's top inset.
  - Back and Forward still restore their own history entry's position, as before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/list/create-list-controller.test.ts`

## Prior art

_not recorded_
