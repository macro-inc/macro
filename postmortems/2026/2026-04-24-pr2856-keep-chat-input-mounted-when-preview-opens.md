---
pr: 2856
title: "fix(soup): keep chat input mounted when preview opens"
date: 2026-04-24
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/SoupChatInput.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): keep chat input mounted when preview opens

[#2856](https://github.com/macro-inc/macro/pull/2856), merged 2026-04-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Opening preview mode and closing it left the soup chat input unable to accept typing.
- Root cause: `SoupChatInputInner` wrapped the input in `<Show when={!soup.previewEntity()}>`. Unmounting `<MarkdownShell>` ran `cleanupLexical`, tearing down all Lexical plugins. On remount, `EditorConfigBuilder.buildHandle()` returned its cached `_handle` — whose plugins had been destroyed — so the editor DOM rendered but keystrokes went nowhere.
- Fix: replace `<Show>` with `classList={{ hidden: !!soup.previewEntity() }}`. The editor stays mounted across preview open/close, preserving its plugin lifecycle.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
