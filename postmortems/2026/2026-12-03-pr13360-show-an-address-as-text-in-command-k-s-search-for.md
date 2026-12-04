---
pr: 13360
title: "fix(search): show an address as text in Command K's Search for"
date: 2026-12-03
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/universal-input/core/input.test.ts"
  - "apps/web/src/features/universal-input/core/input.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(search): show an address as text in Command K's Search for

[#13360](https://github.com/macro-inc/macro/pull/13360), merged 2026-12-03.

## Symptom

While Command K extracted a search draft, an address could display as Unknown Link and log a JSON escaped-character error on each keystroke.

## Root cause

The draft fed raw composer Markdown containing an `m-link` tag to a search field that escapes mention markers on import.

## Fix

`universal-input/core/input.ts` runs `markdownToSearchText` for the search query. The displayed draft and the model's copied query use the extracted text.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/universal-input/core/input.test.ts` covers the address case.

## Prior art

- [#12747](https://github.com/macro-inc/macro/pull/12747): Addressed plain fields and fallback text in Command K search drafts.
