---
pr: 10995
title: "fix(email): keep Tab switching tabs after leaving a search"
date: 2026-11-17
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailSidebar.tsx"
  - "apps/web/src/features/email-view/email-search-focus.test.tsx"
  - "apps/web/src/features/email-view/email-search-focus.ts"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): keep Tab switching tabs after leaving a search

[#10995](https://github.com/macro-inc/macro/pull/10995), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

After Escape in the Email list's search field, Tab moved browser focus through the first row's controls (opening the sender's contact card) instead of switching the Inbox tabs. ArrowDown, Enter and picking a recent search left the keyboard in the same place.

The shared search keys hand the keyboard to whatever the view passes as `focusResults`. Email passed the list element. Email's Tab rule (from the Reminders work) leaves Tab to the browser while the list itself has focus, so the row controls stay reachable. When the search used to close on Escape, landing on the list rarely mattered. Now that the search stays open, every exit from the field landed there.

## Fix

- Email's search hands the keyboard to the split panel instead of the list element. Drive, Reviews, Calls and the Soup views already do this. It is also where focus sits on a fresh Email page, so j/k, Escape (which clears the search) and Tab behave as they do before anyone searches. This covers Escape, ArrowDown and Enter from the field, plus a recent search picked with the keyboard or the pointer.
- While no list is on screen (a saved view that is loading or unavailable), the handoff does nothing. ArrowDown and Enter then stay in the field, as they do for an empty result.
- Email's Tab rule moves unchanged from `EmailSidebar` into `email-search-focus.ts`, so the test can use it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/email-search-focus.test.tsx`

## Prior art

_not recorded_
