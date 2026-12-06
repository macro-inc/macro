---
pr: 2856
title: "fix(soup): keep chat input mounted when preview opens"
date: 2026-04-24
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/SoupChatInput.tsx"
severity: user-facing
source: enriched
---

# fix(soup): keep chat input mounted when preview opens

[#2856](https://github.com/macro-inc/macro/pull/2856), merged 2026-04-24.

## Symptom

The Soup chat composer stopped accepting text after opening and closing a preview.

## Root cause

The `Show` in `SoupChatInputInner` unmounted `MarkdownShell`, destroying its Lexical plugins. Remounting reused the cached handle whose plugins had been cleaned up.

## Fix

Keep the composer mounted in `SoupChatInput.tsx` and toggle its hidden class when preview opens. Attach its hotkeys and focus listeners in `onMount`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
