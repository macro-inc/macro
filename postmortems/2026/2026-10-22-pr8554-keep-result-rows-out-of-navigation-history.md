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
source: backfilled
---

# fix(search): keep result rows out of navigation history

[#8554](https://github.com/macro-inc/macro/pull/8554), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Mobile Search saved loaded result rows and virtualizer measurements with every reachable history entry. #8533 releases obsolete entries, but searches still reachable through Back/Forward could retain their full result data indefinitely. This follows up on #8279 while preserving its query, mode, and return-position restoration.

In a controlled Chromium fixture using the actual Search component and Virtua with stub sources, 100 retained history entries kept 100/100 synthetic row objects alive before this change and 0/100 afterward. The rows carried 256 KiB payloads; measured backing-storage growth fell from 26,214,933 to 533 bytes after collection. These figures demonstrate removal of history-owned row retention, not typical production memory savings or the cause of the reported iOS renderer restarts.

The person-to-DM regression was reproduced in the real deployed app through MCP-controlled Firefox with mobile touch emulation: opening a person changed the row ID, and Back returned to the same viewport with that person missing from their old position. On the corrected preview, the person remains in the same visible position as their current DM row; reopening reaches the same conversation, and repeated app/browser Back and Forward preserve the query, People filter, neighboring rows, and scroll position.

## Fix

History keeps lightweight restoration hints; current search sources own row data:

```text
Search entry: query/category/mode + item anchor + <=200 ordering IDs per mode
        |
        v
Back -> current source rows -> find anchor (<=3 additional pages) -> restore
                             -> missing/exhausted/no progress -> fallback
```

Back may briefly load results instead of showing historical row objects. Item-based restoration accounts for virtualizer measurements and signed offsets below mobile safe-area padding. User interaction or scope changes cancel pending recovery.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/mobile/MobileSearchResults.test.tsx`
- `apps/web/src/features/command/mobile/create-search-result-window.test.ts`
- `apps/web/src/features/command/mobile/create-search-scroll-restoration.test.ts`

## Prior art

_not recorded_
