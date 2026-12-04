---
pr: 13057
title: "fix(search): say Searching on phone while an empty list reads on"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/mobile/create-search-scroll-restoration.test.ts"
  - "apps/web/src/features/command/mobile/create-search-scroll-restoration.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.test.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.ts"
severity: user-facing
source: backfilled
---

# fix(search): say Searching on phone while an empty list reads on

[#13057](https://github.com/macro-inc/macro/pull/13057), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Phone Search reads on by itself through pages that hold no match, but its empty line waited only for the first page, so `has:attachment` alone said "No results" for about seven seconds while it read empty pages and then listed results. The list now says Searching while it is empty, more pages remain and no page failed, as the Search view says Searching while it reads on, and says No results only once the pages run out; the read-on is also a pending phase of the search flow (`search.full-text.pages`).

Saying Searching there made two old dead ends visible, where the list stays empty with pages left but nothing new can come, so they end now too:

- Operators that match nothing (a tag that doesn't exist, two types that exclude each other) listed through the feed and dropped every row, walking the whole feed. They now list nothing and read no pages, as the Search view drops them.
- A scroll restore keeps paging off until the person scrolls, so loading doesn't move the restored rows; a list restored with no rows then never read on. It now reads on, having no rows to move.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/mobile/MobileSearchResults.test.tsx`
- `apps/web/src/features/command/mobile/create-search-scroll-restoration.test.ts`
- `apps/web/src/features/command/queries/mobile-full-text-search.test.ts`

## Prior art

_not recorded_
