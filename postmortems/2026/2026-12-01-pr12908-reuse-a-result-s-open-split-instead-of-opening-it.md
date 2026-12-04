---
pr: 12908
title: "fix(search): reuse a result's open split instead of opening it twice"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): reuse a result's open split instead of opening it twice

[#12908](https://github.com/macro-inc/macro/pull/12908), merged 2026-12-01.

## Symptom

Opening a Search result by row click or Enter could open a second copy of a document already displayed in another split.

## Root cause

The row's first-hit fallback location triggered hosted navigation with duplicates allowed.

## Fix

In `next-soup/utils.ts`, drop the fallback location when plain row activation targets an already-open hosted result. Reuse the existing split and keep explicit hit selection and Shift-open behavior.

## How it was found

_not recorded_

## Prevention

Cover reuse in `apps/web/src/features/next-soup/utils.test.ts` and `soup-view/use-soup-view-hotkeys.test.ts`.

## Prior art

- [#12757](https://github.com/macro-inc/macro/pull/12757): added the first content hit as a row's default destination.
