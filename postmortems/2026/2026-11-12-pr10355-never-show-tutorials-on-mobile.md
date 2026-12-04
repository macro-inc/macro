---
pr: 10355
title: "fix(video-tutorials): never show tutorials on mobile"
date: 2026-11-12
area: "video-tutorials"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.tsx"
  - "apps/web/src/features/video-tutorials/BlockTutorial.test.tsx"
  - "apps/web/src/features/video-tutorials/components/TutorialEntries.tsx"
  - "apps/web/src/features/video-tutorials/components/TutorialShelf.tsx"
  - "apps/web/src/features/video-tutorials/components/TutorialSupportLip.tsx"
  - "apps/web/src/features/video-tutorials/components/TutorialVideoDialog.tsx"
  - "apps/web/src/features/video-tutorials/index.ts"
  - "apps/web/src/features/video-tutorials/views/BlockTutorial.tsx"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/files.md"
  - "docs/agent-guide/home.md"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(video-tutorials): never show tutorials on mobile

[#10355](https://github.com/macro-inc/macro/pull/10355), merged 2026-11-12.

## Symptom

Phone layouts showed video tutorial entries and could open their video dialog.

## Root cause

`TutorialRow`, `TutorialPill`, and `TutorialSidebarItem` could mount in the phone layout.

## Fix

Guard the tutorial entry points in `BlockTutorial.tsx` with `isMobile()`. Phone layouts no longer mount an entry or its video.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
