---
pr: 13447
title: "fix(teammate): search the web through Macro, not a search engine's page"
date: 2026-12-03
area: "teammate"
crates:
  - "starter-agent"
  - "teammate"
paths:
  - "packages/starter-agent/test/__snapshots__/template.test.ts.snap"
  - "packages/teammate/behavior/capabilities/browser/DESIGN.md"
  - "packages/teammate/behavior/capabilities/browser/browse.ts"
  - "packages/teammate/behavior/capabilities/browser/guidance.md"
  - "packages/teammate/behavior/capabilities/browser/index.ts"
  - "packages/teammate/behavior/capabilities/browser/prompt.md"
  - "packages/teammate/behavior/capabilities/browser/test/browse.test.ts"
  - "packages/teammate/behavior/capabilities/browser/test/search.test.ts"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
severity: user-facing
source: backfilled
---

# fix(teammate): search the web through Macro, not a search engine's page

[#13447](https://github.com/macro-inc/macro/pull/13447), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A teammate searching Google in its own browser met Google's "unusual traffic" reCAPTCHA within 20 seconds of its first search, even on a residential proxy. Search engines check every automated browser on IP reputation alone, and the CAPTCHA solver can't reliably clear them. The teammate should never search on a search engine's page.

From the teammate CAPTCHA report (t5jt), fix F6, search half.

## Fix

- `searchWeb` in the browser capability calls `macro.web.search` (cognition's `POST /web/search`, Tavily) as the agent's own account. It returns title, URL and snippet per result, at most 10. Its `browser.search_web` span records the result count, never the query.
- Opening Google's (`google.<tld>` at `/`, `/search` or `/webhp`), Bing's or DuckDuckGo's own search pages is refused before the browser acts, with a pointer to `searchWeb`. Google's other hosts (accounts, mail, docs, maps) still open.
- The browser prompt, guidance and DESIGN.md say to search with `searchWeb` and start subgoals from the site or a found URL.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/browser/test/browse.test.ts`
- `packages/teammate/behavior/capabilities/browser/test/search.test.ts`

## Prior art

_not recorded_
