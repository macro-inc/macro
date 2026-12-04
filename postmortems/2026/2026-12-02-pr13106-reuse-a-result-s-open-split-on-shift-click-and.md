---
pr: 13106
title: "fix(search): reuse a result's open split on Shift-click and Shift+Enter"
date: 2026-12-02
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/view-restoration.test.tsx"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): reuse a result's open split on Shift-click and Shift+Enter

[#13106](https://github.com/macro-inc/macro/pull/13106), merged 2026-12-02.

## Symptom

Shift-opening a search result already shown in another split could create a duplicate.

## Root cause

The Shift path allowed duplicates, and the existing lookup could not identify hosted detail views without an explicit split owner.

## Fix

Resolve the holder of the item's route claim through `SplitManager.paneShowing`. When a different pane already shows the result, route the hit to that pane and activate it.

## How it was found

_not recorded_

## Prevention

Add route-claim and Shift reuse cases in `split-layout/tests/view-restoration.test.tsx` and `features/next-soup/utils.test.ts`.

## Prior art

- [#12908](https://github.com/macro-inc/macro/pull/12908): Added split reuse for ordinary search result opens.
