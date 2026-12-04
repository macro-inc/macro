---
pr: 10292
title: "fix(mentions): say \"Searching\u2026\" only for a slow search, never \"No results\" before sources answer"
date: 2026-11-12
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/util/steady-flag.test.ts"
  - "apps/web/src/lib/core/util/steady-flag.ts"
severity: user-facing
source: enriched
---

# fix(mentions): say "Searching…" only for a slow search, never "No results" before sources answer

[#10292](https://github.com/macro-inc/macro/pull/10292), merged 2026-11-12.

## Symptom

The mentions menu said “No results” while the query was still debouncing or sources were loading.

## Root cause

`MentionsMenu.tsx` used an empty result list as a final result without checking that the sources had answered the typed term.

## Fix

The menu waits for the current term and its sources before showing “No results.” `steady-flag.ts` delays the searching label by 300 ms and holds it for at least 500 ms to avoid flashing on quick answers.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/util/steady-flag.test.ts` covers delay, minimum hold, and gaps. `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx` covers quick and slow searches.

## Prior art

- [#7198](https://github.com/macro-inc/macro/pull/7198): Earlier stabilization of mention results while typing.
