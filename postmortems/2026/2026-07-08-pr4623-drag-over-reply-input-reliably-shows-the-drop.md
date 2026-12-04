---
pr: 4623
title: "fix(channel): drag over reply input reliably shows the drop overlay"
date: 2026-07-08
area: "channel"
crates: []
paths:
  - "js/app/packages/core/directive/fileFolderDrop.ts"
severity: user-facing
source: backfilled
---

# fix(channel): drag over reply input reliably shows the drop overlay

[#4623](https://github.com/macro-inc/macro/pull/4623), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

MarkdownShell applies `use:fileFolderDrop` with undefined options on editors without a file drop config (channel and reply inputs included), and the directive still stopped propagation of every drag event, so drags entering over the editor content never reached the input's DropZone and the drop overlay only triggered when the drag happened to cross the thin padding or footer band around the editor. The directive is now passive when no options are provided: it keeps cancelling the default drop navigation but lets drag events propagate to ancestor drop zones, so the reply (and main) input overlay shows reliably across the full input area and drops attach.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
