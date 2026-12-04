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
source: backfilled
---

# fix(search): open the result from a link in its snippet or name

[#12131](https://github.com/macro-inc/macro/pull/12131), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A search result rendered its matched text as live markdown, so URL text became a link, and a highlight inside the URL cut that link short: pressing the start of it opened a broken page in a new tab instead of the result. Snippets (`SearchContent`, which every snippet renders through: channel message search rows, a result's Show more hits, the agent Search card) and highlighted names (`EntityTitle`, which renders markdown only for a search result with a name highlight, in Search rows and Cmd+K, and `CallRecordName` in call rows) now render inert, as notification previews do, so a press anywhere on them opens the result while their text, link styling and highlight look the same. The `search-snippet` browser test (a local suite, like the other entity fixtures) presses the link in narrow, single-line, wide and full-screen-width rows, a Show more hit, and highlighted document and call names, on desktop and by tap on phone, and checks Chromium's accessibility tree reads each URL as text rather than a link; every one of those cases fails without the change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/browser-test/search-snippet.browser.e2e.ts`
- `apps/web/src/features/entity/browser-test/search-snippet.html`
- `apps/web/src/features/entity/browser-test/search-snippet.tsx`

## Prior art

_not recorded_
