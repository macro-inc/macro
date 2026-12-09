---
pr: 1743
title: "fix: channel drag bug"
date: 2026-03-02
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/Channel.tsx"
  - "js/app/packages/core/directive/fileFolderDrop.ts"
severity: user-facing
source: enriched
---

# fix: channel drag bug

[#1743](https://github.com/macro-inc/macro/pull/1743), merged 2026-03-02.

## Symptom

Dragging some files over a channel produced a spurious “Invalid Attachment Filetype” warning.

## Root cause

In `block-channel/component/Channel.tsx`, the channel copied the file-drop directive's drag validity into the attachment warning state.

## Fix

Stop storing the drag validity in `Channel` and pass a true validity accessor to the drop UI. Clarify the validity argument in `core/directive/fileFolderDrop.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
