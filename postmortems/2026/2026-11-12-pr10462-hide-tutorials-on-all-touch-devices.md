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
source: enriched
---

# fix(video-tutorials): hide tutorials on all touch devices

[#10462](https://github.com/macro-inc/macro/pull/10462), merged 2026-11-12.

## Symptom

Video tutorials still appeared on tablets, landscape phones, and native touch layouts above the phone breakpoint.

## Root cause

The shared tutorial entries used the narrow mobile-layout gate instead of touch-device detection.

## Fix

Use `isTouchDevice()` in `video-tutorials/views/BlockTutorial.tsx` to suppress all tutorial entry types on touch. Remove unused touch tutorial layout wrappers across the host views.

## How it was found

_not recorded_

## Prevention

`features/video-tutorials/BlockTutorial.test.tsx` covers the gate on touch devices.

## Prior art

- [#10355](https://github.com/macro-inc/macro/pull/10355): Previously hid tutorials for the narrower mobile layout.
