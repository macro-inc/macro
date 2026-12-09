---
pr: 13243
title: "fix(drive): let Enter play or dismiss a tutorial beside the file list"
date: 2026-12-03
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/drive-list-activation.test.tsx"
  - "apps/web/src/features/drive-view/drive-list-activation.ts"
  - "apps/web/src/features/drive-view/views/drive-list.tsx"
  - "apps/web/src/features/video-tutorials/components/TutorialEntries.test.tsx"
  - "apps/web/src/features/video-tutorials/components/TutorialEntries.tsx"
  - "docs/agent-guide/calls.md"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/files.md"
severity: user-facing
source: enriched
---

# fix(drive): let Enter play or dismiss a tutorial beside the file list

[#13243](https://github.com/macro-inc/macro/pull/13243), merged 2026-12-03.

## Symptom

Pressing Enter on a Watch tutorial or Dismiss button could open the selected file instead.

## Root cause

Drive and shared Soup list shortcuts captured Enter before button activation and did not yield to these controls.

## Fix

Mark tutorial buttons with `data-owns-enter` and have Drive and Soup list handlers yield to them. Keep keyboard movement focused on the grid when it changes the selected file.

## How it was found

_not recorded_

## Prevention

Add activation coverage in `features/drive-view/drive-list-activation.test.tsx` and `features/video-tutorials/components/TutorialEntries.test.tsx`.

## Prior art

None found.
