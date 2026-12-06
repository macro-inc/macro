---
pr: 8554
title: "fix(search): keep result rows out of navigation history"
date: 2026-10-22
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/contact-items.ts"
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/mobile/create-search-pagination.ts"
  - "apps/web/src/features/command/mobile/create-search-result-window.test.ts"
  - "apps/web/src/features/command/mobile/create-search-result-window.ts"
  - "apps/web/src/features/command/mobile/create-search-scroll-restoration.test.ts"
  - "apps/web/src/features/command/mobile/create-search-scroll-restoration.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): keep result rows out of navigation history

[#8554](https://github.com/macro-inc/macro/pull/8554), merged 2026-10-22.

## Symptom

Mobile Search retained loaded result objects for history entries. Going Back after opening a person as a new DM could also lose that row's position.

## Root cause

Search history stored full rows and measurements, and the person row and newly created one-to-one DM used different identity keys.

## Fix

Persist query and mode, bounded ordering IDs and item anchors, then restore against current results. Key a one-to-one DM by the other participant so opening it preserves the old person's result position.

## How it was found

A Chromium fixture measured history-owned result retention, and a mobile browser reproduction showed the position loss after opening a person.

## Prevention

Add result-window and anchor restoration coverage in `features/command/mobile/create-search-result-window.test.ts`, `create-search-scroll-restoration.test.ts` and `MobileSearchResults.test.tsx`.

## Prior art

- [#8279](https://github.com/macro-inc/macro/pull/8279): Added Back restoration for mobile result data.
- [#8533](https://github.com/macro-inc/macro/pull/8533): Released obsolete navigation entries but left reachable search history entries alive.
