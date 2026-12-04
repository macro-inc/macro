---
pr: 13055
title: "fix(search): stop suggesting a person or tag the search already names"
date: 2026-12-02
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operator-completions.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/mobile-input.browser.e2e.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): stop suggesting a person or tag the search already names

[#13055](https://github.com/macro-inc/macro/pull/13055), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

After `from:` or `tag:` beside values already in the search, the operator suggestions offered those values again. Tapping phone Search's From pill on `from:me OR from:<address>` listed from:me and that address, and the Tag pill listed the tags it already named. Picking one wrote a duplicate operator that changed nothing. Desktop Search and Command K's **Search for** share these suggestions. This is the sibling of the change that stopped offering types the search already names.

`searchOperatorCompletions` now also leaves out a person row (from `from:`, `assignee:` and `author:`, including the rows a typed name offers) or a tag row whose operator the text before the token already has. The comparison reads the terms as written, without quotes and in any case, rather than through `readSearchOperators`. That reader treats a `from:` as plain words when the search covers only email, and the sender still counts as named there. Among senders, `from:me` and the person's own inbox addresses count as one, since `from:me` is mail from any of them. `assignee:` and `author:` compare `me` only with `me`. As with types, rows are left out only where they are listed, so `searchOperatorTypedWhole` and Enter and Tab are unchanged.

Left out: channels (`in:#`) and inboxes (`inbox:`) still offer every value, and a multi-word tag typed without quotes isn't recognised as already named (the suggestions write it quoted).

Docs: the Search guide for agents and the customer Search page now say people and tags aren't suggested again.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/core/search-operator-completions.test.ts`
- `apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts`
- `apps/web/src/features/universal-input/browser-test/mobile-input.browser.e2e.ts`

## Prior art

_not recorded_
