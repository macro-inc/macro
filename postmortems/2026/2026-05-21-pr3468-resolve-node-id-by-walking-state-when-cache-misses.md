---
pr: 3468
title: "fix(md): resolve node id by walking state when cache misses"
date: 2026-05-21
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/plugins/location/locationPlugin.ts"
severity: user-facing
source: backfilled
---

# fix(md): resolve node id by walking state when cache misses

[#3468](https://github.com/macro-inc/macro/pull/3468), merged 2026-05-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Search result clicks that opened a markdown doc with `?node_id=<id>` could fire `GO_TO_NODE_ID_COMMAND` before `nodeIdPlugin`'s id→key cache was populated (e.g. right after a sync-service load or collab reconcile), causing a spurious "Document reference not found" toast for ids that exist in the editor state. The lookup now falls back to walking the live editor state and refreshes the cache on hit.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
