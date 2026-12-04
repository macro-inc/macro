---
pr: 4623
title: "fix(channel): drag over reply input reliably shows the drop overlay"
date: 2026-07-08
area: "channel"
crates: []
paths:
  - "js/app/packages/core/directive/fileFolderDrop.ts"
severity: user-facing
source: enriched
---

# fix(channel): drag over reply input reliably shows the drop overlay

[#4623](https://github.com/macro-inc/macro/pull/4623), merged 2026-07-08.

## Symptom

Dragging a file over the channel reply editor often failed to display the drop overlay or attach the file.

## Root cause

`fileFolderDrop` stopped propagation even when `MarkdownShell` passed no drop options, so drag events did not reach the enclosing `DropZone`.

## Fix

`fileFolderDrop.ts` takes a passive path when it has no options. It still prevents the browser's default drop navigation and lets the enclosing input receive the events.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1743](https://github.com/macro-inc/macro/pull/1743): Earlier drag handling fix for channels.
