---
pr: 4609
title: "fix(soup): gate split-panel soup items query behind view initialization"
date: 2026-07-08
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: enriched
---

# fix(soup): gate split-panel soup items query behind view initialization

[#4609](https://github.com/macro-inc/macro/pull/4609), merged 2026-07-08.

## Symptom

Opening a non-Soup view in a new split sent an unused `POST /items/soup/ast` request.

## Root cause

Every split mounted the Soup provider, whose base items query was enabled whenever search was idle, even before view initialization.

## Fix

The query in `soup-view-context.tsx` now also requires the provider's `enabled()` signal. Actual list initialization or the project view's initial setting enables the query.

## How it was found

The PR body records a browser network observation when opening compose in a new split.

## Prevention

No new regression test added.

## Prior art

None found.
