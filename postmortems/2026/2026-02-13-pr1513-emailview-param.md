---
pr: 1513
title: "fix(soup): emailView param"
date: 2026-02-13
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: enriched
---

# fix(soup): emailView param

[#1513](https://github.com/macro-inc/macro/pull/1513), merged 2026-02-13.

## Symptom

The Soup query omitted the email view parameter.

## Root cause

The request in `soup-view-context.tsx` used `queryFilters()` directly as its body.

## Fix

Spread the filters into the request body and set `emailView` to `'all'` explicitly. This sends the field even when the filters omit it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
