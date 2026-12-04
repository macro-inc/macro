---
pr: 2757
title: "fix(channels): stop escape from bubbling from close mentions menu"
date: 2026-04-22
area: "channels"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "js/app/packages/channel/Input/ChannelInput.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/builder/MarkdownShell.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/builder/buildHandleFromConfig.ts"
  - "js/app/packages/core/component/LexicalMarkdown/builder/types.ts"
severity: user-facing
source: enriched
---

# fix(channels): stop escape from bubbling from close mentions menu

[#2757](https://github.com/macro-inc/macro/pull/2757), merged 2026-04-22.

## Symptom

Pressing Escape with a mention menu open could also trigger a parent hotkey.

## Root cause

`ChannelInput.tsx` had no local Escape guard for inline menus, and the Soup search bar checked only the mention-menu state.

## Fix

The channel composer registers a scoped Escape handler that consumes the event while an inline menu is open. `SoupSearchbar` uses the broader `isInlineMenuOpen` check.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
