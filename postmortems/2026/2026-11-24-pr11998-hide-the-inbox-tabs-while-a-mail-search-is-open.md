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
source: enriched
---

# fix(email): hide the Inbox tabs while a mail search is open

[#11998](https://github.com/macro-inc/macro/pull/11998), merged 2026-11-24.

## Symptom

An Inbox-scoped email search could show Focus, Signal, and Noise tabs, and typing only `in:` could exit search.

## Root cause

The header inferred tab visibility from the effective view, and the search state treated an empty parsed term as an inactive search.

## Fix

`EmailHeader.tsx` and the mobile tab strip use the search-open state to suppress Inbox tabs during a query. `EmailList.tsx` uses that state so an unfinished scope token can keep the search open.

## How it was found

_not recorded_

## Prevention

`email-search-navigation.test.tsx` and `email-view-context.test.tsx` cover scoped queries and navigation.

## Prior art

- [#11940](https://github.com/macro-inc/macro/pull/11940): Introduced `in:<view>` scoping for mail search.
