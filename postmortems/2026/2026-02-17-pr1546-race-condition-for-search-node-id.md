---
pr: 1546
title: "fix: race condition for search node id"
date: 2026-02-17
area: "repo"
crates: []
paths:
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
severity: user-facing
source: enriched
---

# fix: race condition for search node id

[#1546](https://github.com/macro-inc/macro/pull/1546), merged 2026-02-17.

## Symptom

Opening a markdown search result could fail to highlight its target node.

## Root cause

The highlight effect in `MarkdownEditor.tsx` checked `editorReady()` before the asynchronous `idToNodeKeyMap` was populated.

## Fix

Gate the `highlightNodeId` effect on `locationReady()`. This delays the lookup until the location readiness step has run.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
