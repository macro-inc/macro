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
source: enriched
---

# fix(search): read further on Enter at Search further instead of opening a result

[#13061](https://github.com/macro-inc/macro/pull/13061), merged 2026-12-02.

## Symptom

Pressing Enter on the focused Search further button could open the highlighted result instead of loading more matches.

## Root cause

The list's capture-phase hotkey claimed Enter because the button did not declare that it owns the key.

## Fix

`search-further.tsx` marks the button with `data-owns-enter`. `use-soup-view-hotkeys.ts` yields to marked native controls.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts` covers Enter on the button.

## Prior art

None found.
