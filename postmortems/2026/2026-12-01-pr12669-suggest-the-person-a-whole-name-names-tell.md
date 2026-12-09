---
pr: 12669
title: "fix(search): suggest the person a whole name names; tell channels apart"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/components/view-shell/trailing-name.ts"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.test.ts"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.ts"
  - "apps/web/src/features/email-view/search/email-search-operators.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-suggestions.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-values.test.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-values.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/lib/i18n/locales/en/search-operators.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): suggest the person a whole name names; tell channels apart

[#12669](https://github.com/macro-inc/macro/pull/12669), merged 2026-12-01.

## Symptom

Searching for a full person name could suggest another person based only on the last word. Names containing digits and unquoted multiword assignees could also fail.

## Root cause

Search completions considered the last token rather than matching the complete name or operator value.

## Fix

The completion code matches whole names and multiword operator values. It also suppresses completed-case variants, distinguishes identically named channels, and scopes suggested status values to the selected type.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/core/search-operator-completions.test.ts` and `soup-view/filters-bar/search-operator-values.test.ts` cover completions and values.

## Prior art

None found.
