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
source: enriched
---

# fix(email): keep Tab switching tabs after leaving a search

[#10995](https://github.com/macro-inc/macro/pull/10995), merged 2026-11-17.

## Symptom

Tab after leaving Email search could focus controls in the first row instead of switching Inbox tabs.

## Root cause

The search focused the grid element, and Email intentionally lets browser Tab navigate row controls when the grid itself has focus.

## Fix

`email-search-focus.ts` sends search focus to the split panel and shares the tab-switch predicate with `EmailSidebar.tsx`. `email-view.tsx` uses this path when leaving the search field or choosing a recent query.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-view/email-search-focus.test.tsx` covers the search focus and tab-switch rules.

## Prior art

None found.
