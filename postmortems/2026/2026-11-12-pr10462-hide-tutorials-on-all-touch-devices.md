---
pr: 10462
title: "fix(video-tutorials): hide tutorials on all touch devices"
date: 2026-11-12
area: "video-tutorials"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/components/ChannelsEmptyState.tsx"
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/external-view/external-view.tsx"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/video-tutorials/BlockTutorial.test.tsx"
  - "apps/web/src/features/video-tutorials/components/TutorialEntries.tsx"
  - "apps/web/src/features/video-tutorials/components/TutorialShelf.tsx"
  - "apps/web/src/features/video-tutorials/views/BlockTutorial.tsx"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/calls.md"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/home.md"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(video-tutorials): hide tutorials on all touch devices

[#10462](https://github.com/macro-inc/macro/pull/10462), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Video tutorials were hidden only in the phone layout (touch and under 640px), so tablets, phones turned to landscape and the native iOS and Android apps at wider widths still showed them. Tutorials should not show on any touch device.

Task: https://macro.com/app/task/01a1d08a-62a7-79d0-9772-4126c6a1cb89

## Fix

The three entry components in `features/video-tutorials/views/BlockTutorial.tsx` (`TutorialRow`, `TutorialPill`, `TutorialSidebarItem`) are still where the gate sits. Every entry mounts through them, so on a touch device no entry, dialog, `<video>` or poster mounts and nothing is fetched. They now check `isTouchDevice()` from `@core/mobile/isTouchDevice` instead of `isMobile()`.

`isTouchDevice()` is the app's existing touch check. It is the same signal that sets `html[data-touch-device]` and the `touch:` / `not-touch:` variants, and other touch-only UI decides with it. It reads `(pointer: coarse)`, which is the device's **primary** pointer. The result, at any width:

- Phones in either orientation, tablets, and the iOS and Android apps report a coarse primary pointer, so they show no tutorials.
- A desktop with a mouse or trackpad, including a narrow window, still shows them.
- A touchscreen laptop reports its trackpad or mouse as the primary pointer, so it is treated as a desktop and still shows tutorials. That holds even while someone taps the screen. Per-input switching (`isModality('touch')`) is deliberately not used.
- The helper latches on when the pointer turns coarse and re-reads on resize or rotation, so entries mount or unmount when the device class changes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/video-tutorials/BlockTutorial.test.tsx`

## Prior art

_not recorded_
