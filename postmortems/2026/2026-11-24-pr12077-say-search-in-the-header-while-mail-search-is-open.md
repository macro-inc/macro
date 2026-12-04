---
pr: 12077
title: "fix(email): say Search in the header while mail search is open"
date: 2026-11-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/email-search-navigation.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): say Search in the header while mail search is open

[#12077](https://github.com/macro-inc/macro/pull/12077), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

While Mail's search field is open, the header now says Search, even when the field is empty and the open view's mail is still listed; before, it named that view (Signal). `shownTab` is `search` whenever the field is open (or holds text) and no search with words and an `in:` filter is on screen, so the desktop sidebar selects nothing then, as it already does for a typed search of all mail, and text with no words yet with no search before it (a pasted `in:`) reads Search too, on desktop and in the touch pill strip. Closing the field brings back the tab and its name; saved views and tag views keep their own titles, and Spam and Trash, which have no search, keep theirs.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/email-search-navigation.test.tsx`
- `apps/web/src/features/email-view/email-view-context.test.tsx`

## Prior art

_not recorded_
