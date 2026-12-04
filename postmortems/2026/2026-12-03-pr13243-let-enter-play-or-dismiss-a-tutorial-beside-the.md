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
source: backfilled
---

# fix(drive): let Enter play or dismiss a tutorial beside the file list

[#13243](https://github.com/macro-inc/macro/pull/13243), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Drive's file list runs its Enter (open the selected file) from the document's capture phase over the whole pane and never yielded it, so Enter on a "Watch tutorial" entry or its Dismiss opened the selected file instead; the lists on the Soup list keys (CRM Companies, Calls) did the same to their tutorial row. The tutorial buttons now carry `data-owns-enter`, Drive's list leaves Enter to such a control while other buttons and a row's checkbox still leave it to the list, and moving with the arrows or j/k focuses Drive's list (as Agents' does) so Enter opens the file the highlight landed on.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/drive-view/drive-list-activation.test.tsx`
- `apps/web/src/features/video-tutorials/components/TutorialEntries.test.tsx`

## Prior art

_not recorded_
