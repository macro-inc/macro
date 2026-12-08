---
pr: 4807
title: "fix: make active split more emphasized"
date: 2026-07-14
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/ui/components/Dropdown.tsx"
  - "apps/web/src/components/ui/components/Surface.tsx"
  - "apps/web/src/features/block-canvas/component/Block.tsx"
  - "apps/web/src/features/block-canvas/component/CanvasController.tsx"
  - "apps/web/src/features/block-chat/component/Chat.tsx"
  - "apps/web/src/features/block-code/component/Block.tsx"
  - "apps/web/src/features/block-email/component/Email.tsx"
  - "apps/web/src/features/block-email/component/date-selector.tsx"
  - "apps/web/src/features/block-image/component/Block.tsx"
  - "apps/web/src/features/block-pdf/component/Block.tsx"
  - "apps/web/src/features/block-unknown/component/Block.tsx"
  - "apps/web/src/features/block-video/component/Block.tsx"
  - "apps/web/src/features/channel/Bots/BotInviteSelect.tsx"
  - "apps/web/src/features/channel/Bots/ChannelMultiSelect.tsx"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-file-dropzone.tsx"
severity: user-facing
source: enriched
---

# fix: make active split more emphasized

[#4807](https://github.com/macro-inc/macro/pull/4807), merged 2026-07-14.

## Symptom

The active split was hard to distinguish visually.

## Root cause

_not recorded_

## Fix

`SplitPanel.tsx` uses `showsSplitFocus` to emphasize the active split with a stronger shadow. The shared surface supplies a default background, and menu components set their own `bg-menu` class.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
