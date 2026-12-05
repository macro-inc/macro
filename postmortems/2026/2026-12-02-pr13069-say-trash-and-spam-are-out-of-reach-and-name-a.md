---
pr: 13069
title: "fix(search): say Trash and Spam are out of reach, and name a missing channel or label"
date: 2026-12-02
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.ts"
  - "apps/web/src/features/next-soup/core/search-unmatched.test.ts"
  - "apps/web/src/features/next-soup/core/search-unmatched.ts"
  - "apps/web/src/features/next-soup/soup-view/empty-states.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-empty-state.tsx"
  - "apps/web/src/lib/i18n/locales/en/search-results.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): say Trash and Spam are out of reach, and name a missing channel or label

[#13069](https://github.com/macro-inc/macro/pull/13069), merged 2026-12-02.

## Symptom

Search offered generic advice for Trash or Spam queries it could never match, and did not explain a misspelled channel in a bare In filter.

## Root cause

The empty-state logic did not distinguish unsupported mail folders or treat an unresolved bare In value as a channel candidate.

## Fix

Detect the effective Trash or Spam scope and offer the corresponding Mail destination. Add unknown-channel guidance for unresolved bare In values.

## How it was found

_not recorded_

## Prevention

Cover both cases in `apps/web/src/features/next-soup/core/search-unmatched.test.ts` and `soup-view/empty-states.test.tsx`.

## Prior art

- [#12756](https://github.com/macro-inc/macro/pull/12756): introduced search empty-state explanations.
