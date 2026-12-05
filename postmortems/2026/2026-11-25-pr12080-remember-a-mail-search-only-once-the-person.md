---
pr: 12080
title: "fix(email): remember a Mail search only once the person settles on it"
date: 2026-11-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/ListHeader.test.tsx"
  - "apps/web/src/components/view-shell/list-search-keys.ts"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/email-search-navigation.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.test.ts"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.ts"
  - "apps/web/src/features/email-view/search/recent-searches.test.ts"
  - "apps/web/src/features/email-view/search/recent-searches.ts"
  - "apps/web/src/features/email-view/views/mobile/email-search.test.tsx"
  - "apps/web/src/features/email-view/views/mobile/email-search.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): remember a Mail search only once the person settles on it

[#12080](https://github.com/macro-inc/macro/pull/12080), merged 2026-11-25.

## Symptom

Mail recent searches filled up with partial words typed on the way to a query or operator.

## Root cause

The search field saved its current text on blur without checking whether the user had committed it or seen its results.

## Fix

Save on explicit Enter, selection of a recent search, opening a genuine result, or leaving a focused search that has results. Compact superseded prefixes and preserve the active `in:` filter.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/components/view-shell/ListHeader.test.tsx` and `features/email-view/email-search-navigation.test.tsx` for committing recent searches.

## Prior art

None found.
