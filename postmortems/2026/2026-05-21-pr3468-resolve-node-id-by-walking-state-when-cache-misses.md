---
pr: 3468
title: "fix(md): resolve node id by walking state when cache misses"
date: 2026-05-21
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/plugins/location/locationPlugin.ts"
severity: user-facing
source: enriched
---

# fix(md): resolve node id by walking state when cache misses

[#3468](https://github.com/macro-inc/macro/pull/3468), merged 2026-05-21.

## Symptom

Opening a Markdown search result could display “Document reference not found” even though the target node existed.

## Root cause

The `GO_TO_NODE_ID_COMMAND` handler could run before the node ID plugin populated its ID-to-key cache after load or reconciliation.

## Fix

In `plugins/location/locationPlugin.ts`, resolution falls back to walking the current editor state on a cache miss. A match refreshes the cache and gives the handler the live node key.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
