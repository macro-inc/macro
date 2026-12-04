---
pr: 10515
title: "fix(desktop): open the channel file picker without a type filter"
date: 2026-11-12
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/InputActions.tsx"
  - "apps/web/src/features/channel/Input/accepted-file-types.ts"
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/attach.browser.e2e.ts"
  - "apps/web/src/features/channel/Input/tests/attach-files-action.test.tsx"
severity: user-facing
source: enriched
---

# fix(desktop): open the channel file picker without a type filter

[#10515](https://github.com/macro-inc/macro/pull/10515), merged 2026-11-12.

## Symptom

Choosing a file through the macOS channel composer's picker attached nothing, while paste and drop still worked.

## Root cause

The channel picker set an extension accept list, unlike the working agent picker in the same desktop runtime.

## Fix

Use `channelFilePickerAccept` in `ChannelInput.tsx` and the default attachment action. Omit the accept filter on desktop and keep the channel list elsewhere.

## How it was found

The PR body records comparing the working agent picker and channel paste and drop with failing channel picks.

## Prevention

Cover picker arguments in `attach-files-action.test.tsx` and `attach.browser.e2e.ts`.

## Prior art

None found.
