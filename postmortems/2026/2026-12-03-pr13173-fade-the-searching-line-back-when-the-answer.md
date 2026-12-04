---
pr: 13173
title: "fix(search): fade the Searching line back when the answer lands as it appears"
date: 2026-12-03
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/views/browser-test/playwright.config.ts"
  - "apps/web/src/features/command/views/browser-test/searching-line.browser.e2e.ts"
  - "apps/web/src/features/command/views/browser-test/searching-line.html"
  - "apps/web/src/features/command/views/browser-test/searching-line.tsx"
  - "apps/web/src/features/command/views/command-results.test.tsx"
  - "apps/web/src/features/command/views/command-results.tsx"
  - "apps/web/src/features/command/views/searching-line.ts"
  - "apps/web/src/lib/core/util/steady-flag.test.ts"
  - "apps/web/src/lib/core/util/steady-flag.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): fade the Searching line back when the answer lands as it appears

[#13173](https://github.com/macro-inc/macro/pull/13173), merged 2026-12-03.

## Symptom

The Searching line under Command K and phone results could linger for nearly half a second after a fast answer arrived.

## Root cause

The indicator's minimum visible duration applied even if the search finished during its entrance.

## Fix

Fade the line in and reverse that fade if the answer arrives before it completes. Keep the visible hold for slower searches.

## How it was found

Status timer measurements showed several results arriving within 85 ms of the line appearing while it stayed visible over 400 ms more.

## Prevention

Updated `command-results.test.tsx`, `steady-flag.test.ts`, and the Command K browser regression.

## Prior art

None found.
