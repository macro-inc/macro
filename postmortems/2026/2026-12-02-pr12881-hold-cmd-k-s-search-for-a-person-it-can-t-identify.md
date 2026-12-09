---
pr: 12881
title: "fix(search): hold Cmd+K's search for a person it can't identify"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "apps/web/src/features/universal-input/core/input.ts"
  - "apps/web/src/features/universal-input/core/recipient-references.test.ts"
  - "apps/web/src/features/universal-input/core/search.test.ts"
  - "apps/web/src/features/universal-input/core/search.ts"
  - "apps/web/src/features/universal-input/queries/extracted-search.test.ts"
  - "apps/web/src/features/universal-input/views/search-draft.tsx"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): hold Cmd+K's search for a person it can't identify

[#12881](https://github.com/macro-inc/macro/pull/12881), merged 2026-12-02.

## Symptom

An inferred Command-K search could run with a person it could not identify, broadening the results to several people.

## Root cause

Model-extracted names no longer added to `resolveSearchFilters`' unresolved constraints and reached the backend as name searches.

## Fix

Hold inferred person operators or filters until the user identifies the target, and preserve the hold through unrelated edits. Allow typed names to search by name and quote multiword operator values.

## How it was found

_not recorded_

## Prevention

Update unresolved-person coverage in `universal-input/core/recipient-references.test.ts`, `core/search.test.ts` and `queries/extracted-search.test.ts`.

## Prior art

None found.
