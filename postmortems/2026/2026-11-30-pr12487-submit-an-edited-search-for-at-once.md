---
pr: 12487
title: "fix(universal-input): submit an edited Search for at once"
date: 2026-11-30
area: "universal-input"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/next-soup/embedded-search.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/universal-input/browser-test/fixture.tsx"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "apps/web/src/features/universal-input/primitives/universal-input.test.ts"
  - "apps/web/src/features/universal-input/primitives/universal-input.ts"
  - "apps/web/src/features/universal-input/views/search-draft.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(universal-input): submit an edited Search for at once

[#12487](https://github.com/macro-inc/macro/pull/12487), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

In Command K's universal input, once **Search for** was edited, **Search Macro** and Cmd/Ctrl+Enter did nothing until extraction answered for the edited draft, and the results list disappeared in the meantime. Every keystroke in Search for is a new revision and the extraction queue keeps one request in flight, so the wait was the request for an earlier keystroke plus one more, each up to the client's 15 s timeout. Search extraction suggests only the words and the filters, and an edited Search for has typed both, so nothing it could return changes the search.

Measured on a local build against dev, with the flag forced on in one tab and extraction held 15 s in that tab to stand in for a slow model:

| | Before | After |
| --- | --- | --- |
| Search Macro clicked right after editing Search for | disabled for 29.7 s | opens Search at once (about 0.1 s) |
| Cmd/Ctrl+Enter in the main input right after the edit | nothing for about 30 s | opens Search at once |
| Phone: results for the edited Search for | hidden for 29.9 s | never hidden |
| Search for edited before the first extraction answered | never enabled (over 60 s: once both extractions time out the search stays paused until the next edit) | opens Search on the typed text at once |
| Cmd/Ctrl+Enter inside Search for | never submits | opens Search |

With dev's extractor at today's speed (0.4 to 2 s per call) the block lasted 0.4 to 0.9 s after the last keystroke.

## Fix

`pending()` held every typed draft except AI until `extracted()` matched the current revision. A search whose words and filters are both typed, the rule the extraction-error branch already used, now neither waits for extraction nor asks for it. Editing Search for always marks the filters typed, also before the first extraction lands, so the edited text is the whole search. Before, an early edit left the filters model-owned: the late extraction then prepended operators to the typed text, and an extraction error paused the search until the next edit.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/universal-input/browser-test/fixture.tsx`
- `apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts`
- `apps/web/src/features/universal-input/primitives/universal-input.test.ts`

## Prior art

_not recorded_
