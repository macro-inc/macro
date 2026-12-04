---
pr: 12229
title: "fix(search): read a tag named by an emoji or holding quotes as typed"
date: 2026-11-25
area: "search"
crates:
  - "docs"
  - "search_service"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operator-completions.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.ts"
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/next-soup/soup-view/search-operator-lookup.test.ts"
  - "apps/web/src/features/next-soup/soup-view/search-operator-lookup.ts"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "crates/search_service/src/domain/operator_names.rs"
  - "crates/search_service/src/domain/operator_names/test.rs"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): read a tag named by an emoji or holding quotes as typed

[#12229](https://github.com/macro-inc/macro/pull/12229), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Opening Search on a tag reaches it whatever its name: every opener (a tag chip, the tag picker, a tag mention, the tags card) writes `tag:<name>` bound to the tag's ids. Typing or picking a tag carries no binding, and two kinds of name then found nothing:

- A name with no letter or digit, such as an emoji-only tag. `tag:🔥`, typed or picked from the field's own suggestion row, was read as a word by the search service and the field, since an operator's value needed a letter or digit.
- A name holding double quotes. A typed term drops its quotes, so `tag:"Q3 Plan"` matched no tag named `Q3 "Plan"`, and the field's suggestion for it wrote the quotes into the value.

## Fix

Both readers apply the same two rules, held together by the shared `typed_operators.json`:

```
tag:🔥       letter, digit or other non-ASCII ──► operator ──► caller's tag "🔥"
tag:-        ASCII punctuation alone          ──► word (unchanged)
tag:"Q3 Plan" ───────────────────────────────────► operator ──► tag 'Q3 "Plan"' (label's quotes left out)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/core/search-operator-completions.test.ts`
- `apps/web/src/features/next-soup/core/search-operators.test.ts`
- `apps/web/src/features/next-soup/soup-view/search-operator-lookup.test.ts`

## Prior art

_not recorded_
