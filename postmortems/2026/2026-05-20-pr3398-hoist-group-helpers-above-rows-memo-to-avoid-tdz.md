---
pr: 3398
title: "fix(soup): hoist group helpers above rows memo to avoid TDZ"
date: 2026-05-20
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: enriched
---

# fix(soup): hoist group helpers above rows memo to avoid TDZ

[#3398](https://github.com/macro-inc/macro/pull/3398), merged 2026-05-20.

## Symptom

Opening a Soup view with cached groups and a restored group selection could crash the view with a before-initialization error.

## Root cause

`rows` in `soup-view-context.tsx` ran synchronously on creation and could call `buildGroupMeta` and `groupQueries` before either was initialized.

## Fix

Move the group helpers above the `rows` memo. Cached grouped data can now take the grouped branch on the first run.

## How it was found

The PR body records the exception and the cached-data conditions that triggered it.

## Prevention

No new regression test added.

## Prior art

None found.
