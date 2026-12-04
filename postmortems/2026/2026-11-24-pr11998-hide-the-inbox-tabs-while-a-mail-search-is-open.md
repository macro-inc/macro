---
pr: 11998
title: "fix(email): hide the Inbox tabs while a mail search is open"
date: 2026-11-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/constants.ts"
  - "apps/web/src/features/email-view/email-search-navigation.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "apps/web/src/features/email-view/views/mobile/email-tabs.tsx"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/view-tours.md"
severity: user-facing
source: backfilled
---

# fix(email): hide the Inbox tabs while a mail search is open

[#11998](https://github.com/macro-inc/macro/pull/11998), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Mail's search field takes `in:<view>` to narrow a search (#11940). A search whose text named an Inbox view (`in:inbox`, `in:focus`, `in:signal`, `in:noise`), or started to, put the Focus, Signal and Noise tabs back in the header. Typing `in:` before picking a view also left the search: its parsed words were empty, so the header returned to Inbox and the list to the inbox rows. Those tabs are not meant to show during a search; the `in:` text in the field is what shows the scope.

## Fix

- `searchOpen` in the view context is the field's text, not its parsed words, and `showsInboxTabs` is the one answer the header, the breadcrumb and the phone strip read.
- `parsedSearch` is now the search on screen: text with no words keeps the previous value. The list, the header, the sidebar, the empty state, the Archived label and the scroll reset already read it, so they describe the same rows. Only code that works on the typed text (narrowing a search, suggestions) parses that text.
- The phone's pill strip moved from `email-view.tsx` to `views/mobile/email-tabs.tsx`, unchanged apart from the rule.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/email-search-navigation.test.tsx`
- `apps/web/src/features/email-view/email-view-context.test.tsx`

## Prior art

_not recorded_
