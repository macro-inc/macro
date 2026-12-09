---
pr: 6002
title: "fix(md): restyle link preview and actions menu, fix click"
date: 2026-08-27
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-channel/component/Compose.tsx"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/tests/input-slots.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/FloatingLinkMenu.tsx"
  - "apps/web/src/lib/core/component/Link.tsx"
severity: user-facing
source: enriched
---

# fix(md): restyle link preview and actions menu, fix click

[#6002](https://github.com/macro-inc/macro/pull/6002), merged 2026-08-27.

## Symptom

Clicking a floating editor control in a channel composer could refocus the editor.

## Root cause

The click handlers in `Compose.tsx` and `ChannelInput.tsx` were delegated, allowing clicks from portaled editor controls to reach the composer wrapper.

## Fix

The composer wrappers use native `on:click` handlers. `FloatingLinkMenu.tsx` also moves the preview and actions onto the shared menu surface, and `Link.tsx` supports the larger preview text size.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Input/tests/input-slots.test.tsx` verifies that clicking the editor focuses it and clicking a portaled control does not.

## Prior art

None found.
