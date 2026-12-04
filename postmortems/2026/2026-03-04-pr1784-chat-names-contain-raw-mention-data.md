---
pr: 1784
title: "Fix: chat names contain raw mention data"
date: 2026-03-04
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/SoupChatInput.tsx"
  - "js/app/packages/lexical-core/utils/parsers.ts"
severity: user-facing
source: enriched
---

# Fix: chat names contain raw mention data

[#1784](https://github.com/macro-inc/macro/pull/1784), merged 2026-03-04.

## Symptom

Chat titles derived from the first message could include raw mention markup.

## Root cause

`SoupChatInputInner` in `SoupChatInput.tsx` derived the title directly from the Markdown query.

## Fix

`SoupChatInputInner` converts the query with `markdownToPlainText` before taking its first line. `parsers.ts` adds document-card parsing and runs it alongside the existing mention and snapshot parsers.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
