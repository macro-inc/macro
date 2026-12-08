---
pr: 13075
title: "fix(search): send a type picked from Search's filters as type: does"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: enriched
---

# fix(search): send a type picked from Search's filters as type: does

[#13075](https://github.com/macro-inc/macro/pull/13075), merged 2026-12-02.

## Symptom

Picking Docs in Search could show only a few results even when the service returned a full page.

## Root cause

`buildSoupSearchRequest` mapped include filters but omitted the Docs seed's task exclusion. Tasks occupied the result page and were removed by the client predicate.

## Fix

`search-operators.ts` maps selected types to `type:` tokens. `soup-view-context.tsx` prepends those tokens to request text when the user enters search words.

## How it was found

A replay returned 96 hits for one query, 93 of them tasks. The equivalent typed Docs operator returned only documents.

## Prevention

`apps/web/src/features/next-soup/core/search-operators.test.ts` and `soup-view/soup-view-context.mount.test.tsx` cover token mapping and the request.

## Prior art

None found.
