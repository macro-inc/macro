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
source: backfilled
---

# fix(video-tutorials): never show tutorials on mobile

[#10355](https://github.com/macro-inc/macro/pull/10355), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Video tutorial entries (rows, empty-state pills and sidebar items) and their video dialog showed in phone layouts. Tutorials should never show on mobile.

Task: https://macro.com/app/task/01a1cb95-efab-7172-8c51-f3ad50119262

## Fix

Every tutorial entry mounts through one of three components in `features/video-tutorials/views/BlockTutorial.tsx`: `TutorialRow`, `TutorialPill` and `TutorialSidebarItem`. They now render nothing when `isMobile()` is true, so on phones no entry, dialog, `<video>` or poster mounts and nothing is fetched. No view mounts the dialog any other way, and nothing opens a tutorial on its own (no command or menu entry, no automatic prompt).

"Mobile" is the app's existing phone-layout definition, `isMobile()` from `@core/mobile/isMobile` (a primarily touch device under 640px wide; the same check behind the `mobile:` variant). That covers phones in the browser and in the native iOS and Android apps. Tablets, a phone turned to landscape at 640px or wider, and a narrow desktop window keep their tutorials, the same as every other phone-only layout choice in the app. The check reacts to changes, so rotating or resizing past the breakpoint mounts or unmounts the entries.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/video-tutorials/BlockTutorial.test.tsx`

## Prior art

_not recorded_
