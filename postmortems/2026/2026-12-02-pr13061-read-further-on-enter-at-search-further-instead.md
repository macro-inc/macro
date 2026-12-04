---
pr: 13061
title: "fix(search): read further on Enter at Search further instead of opening a result"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/search-further.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): read further on Enter at Search further instead of opening a result

[#13061](https://github.com/macro-inc/macro/pull/13061), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Tabbing to **No matches in the next pages. Search further** in the Search view and pressing Enter opened the highlighted first result in the Search pane instead of reading further: the list's Enter hotkey runs during capture and yields only to buttons marked `data-owns-enter`. The button now carries that marker, as Search's **Show more chats** button does, so Enter reads on like Space and a click. Shift+Enter never made that check, so on any button marked this way (Search further, Show more chats, Clear search, a CRM sort header) it opened the highlighted row in a new split; it now leaves the button its key too.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts`

## Prior art

_not recorded_
