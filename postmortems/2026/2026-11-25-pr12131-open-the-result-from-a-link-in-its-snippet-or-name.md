---
pr: 12131
title: "fix(search): open the result from a link in its snippet or name"
date: 2026-11-25
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/entity/browser-test/search-snippet.browser.e2e.ts"
  - "apps/web/src/features/entity/browser-test/search-snippet.html"
  - "apps/web/src/features/entity/browser-test/search-snippet.tsx"
  - "apps/web/src/features/entity/components/CallRecordName.tsx"
  - "apps/web/src/features/entity/extractors-search/search-content.tsx"
  - "apps/web/src/features/entity/extractors/entity-title.tsx"
severity: user-facing
source: enriched
---

# fix(search): open the result from a link in its snippet or name

[#12131](https://github.com/macro-inc/macro/pull/12131), merged 2026-11-25.

## Symptom

Clicking link text in a search snippet or highlighted name could open a broken URL instead of opening the result.

## Root cause

The result rendered live markdown links. A highlight inside a URL could split it and leave a clickable partial URL.

## Fix

Make `SearchContent`, highlighted `EntityTitle`, and `CallRecordName` inert. A press on the preview now reaches the surrounding result row while retaining the visible formatting.

## How it was found

_not recorded_

## Prevention

`search-snippet.browser.e2e.ts` verifies that pressing links inside snippets reaches the result action.

## Prior art

None found.
