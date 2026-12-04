---
pr: 1546
title: "fix: race condition for search node id"
date: 2026-02-17
area: "repo"
crates: []
paths:
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
severity: user-facing
source: backfilled
---

# fix: race condition for search node id

[#1546](https://github.com/macro-inc/macro/pull/1546), merged 2026-02-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Changed the guard in the highlightNodeId effect from editorReady() to locationReady() in MarkdownEditor.tsx, which adds a setTimeout delay ensuring the async idToNodeKeyMap population completes before the node lookup command fires.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
