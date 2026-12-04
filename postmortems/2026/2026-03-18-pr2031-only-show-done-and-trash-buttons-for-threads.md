---
pr: 2031
title: "fix(block-email): only show Done and Trash buttons for threads owned by the user"
date: 2026-03-18
area: "block-email"
crates: []
paths:
  - "js/app/packages/block-email/component/TopBar.tsx"
severity: user-facing
source: enriched
---

# fix(block-email): only show Done and Trash buttons for threads owned by the user

[#2031](https://github.com/macro-inc/macro/pull/2031), merged 2026-03-18.

## Symptom

The email top bar offered Done and Trash on threads from mailboxes the current user did not own.

## Root cause

Those tools in `js/app/packages/block-email/component/TopBar.tsx` had no ownership condition.

## Fix

Add an `isOwnThread` predicate that compares the thread's `link_id` to the user's linked mailbox IDs. Set it as the condition for both tools.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
