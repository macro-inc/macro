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
source: backfilled
---

# fix(search): reuse a result's open split instead of opening it twice

[#12908](https://github.com/macro-inc/macro/pull/12908), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

A Search row click or Enter opens a result at its first content hit. A hosted detail (a Drive document on desktop, a call, a review) opened at a location goes to the router with `allowDuplicate`, which turns off the router's check for a split already showing it. So with a document already open in another split, clicking its row in Search, or pressing Enter on it, replaced Search with a second copy. Without a location the same open reuses that split. Only clicking a hit passed a location before rows took their first hit, so this came with that change.

## Fix

- `next-soup/utils.ts` `openEntity`: the row's fallback location (`getRowClickFallbackLocation`) is dropped when the open would be hosted and a split already shows the result (`splitManager.findOpenView(content)`). The result then opens without it, and that split is reused where it is.
  - Opens that aren't hosted keep the hit, since the router hands it to the split holding the result. This covers agent sessions, and documents on touch.
  - Shift asks for a new split, and keeps the hit.
  - A hit that was clicked keeps its location.
- `soup-view/use-soup-view-hotkeys.ts`: Enter passed a result's one hit as an explicit location, which skipped the check. Every kind except email gets that same hit from the row's own rule, so Enter now passes it only for an email, as before.
- Docs: the agent guide's Search paragraph states the rule. docs.macro.com's search page says a document open in another split isn't opened a second time.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts`
- `apps/web/src/features/next-soup/utils.test.ts`

## Prior art

_not recorded_
