---
pr: 12040
title: "fix(email): hide the Inbox tabs as soon as mail search opens"
date: 2026-11-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/ListHeader.test.tsx"
  - "apps/web/src/components/view-shell/ListHeader.tsx"
  - "apps/web/src/components/view-shell/list-search-keys.ts"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/email-search-navigation.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): hide the Inbox tabs as soon as mail search opens

[#12040](https://github.com/macro-inc/macro/pull/12040), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Mail's Focus, Signal and Noise tabs hid only once the search field held text (#11998), so an open, empty field still showed them. An open search field is a search, empty or not: the tabs go as soon as it opens, and come back on the tab that was open before when it closes.

## Fix

Whether the field is open was known only to the field itself (`ListHeaderSearch` on desktop, the search page on touch). The field on screen now registers with the mail view (`registerSearchField`: whether it is open, and how to close it), and `showsInboxTabs` is false for as long as it is open. A registration rather than a second copy of the state, because the touch page is open only while its flag and tab allow it.

`ListHeaderSearch` takes an optional `open`, so the mail header owns that state and can close the field. A field kept that way also counts as a search for the list's Escape. Other views pass no `open` and are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ListHeader.test.tsx`
- `apps/web/src/features/email-view/email-search-navigation.test.tsx`
- `apps/web/src/features/email-view/email-view-context.test.tsx`

## Prior art

_not recorded_
