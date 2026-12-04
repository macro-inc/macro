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
source: enriched
---

# fix(teammate): search the web through Macro, not a search engine's page

[#13447](https://github.com/macro-inc/macro/pull/13447), merged 2026-12-03.

## Symptom

Search-engine pages could interrupt teammate browser searches with a human-verification challenge.

## Root cause

The browser capability opened search-engine result pages directly for web queries.

## Fix

Add `searchWeb` using the app's search service and update the browser guidance to use it. Refuse direct navigation to search-engine search pages before opening them.

## How it was found

A teammate browser run reported a human-verification challenge shortly after its first search.

## Prevention

Add capability tests in `packages/teammate/behavior/capabilities/browser/test/search.test.ts` and `browse.test.ts`.

## Prior art

None found.
