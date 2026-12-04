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
source: enriched
---

# fix(email): hide the Inbox tabs as soon as mail search opens

[#12040](https://github.com/macro-inc/macro/pull/12040), merged 2026-11-24.

## Symptom

The Mail Inbox tabs stayed visible when the search field opened with no text.

## Root cause

Tab visibility depended on search content because the active field owned its open state locally.

## Fix

Register the active desktop or touch search field with the Mail view and drive `showsInboxTabs` from whether it is open. Give `ListHeaderSearch` a controlled open state so Escape and view changes can close it and restore the previous tab.

## How it was found

_not recorded_

## Prevention

Update `ListHeader.test.tsx`, `email-search-navigation.test.tsx` and `email-view-context.test.tsx` for open, empty and closed search states.

## Prior art

- [#11998](https://github.com/macro-inc/macro/pull/11998): Earlier Inbox tab visibility change that depended on typed text.
