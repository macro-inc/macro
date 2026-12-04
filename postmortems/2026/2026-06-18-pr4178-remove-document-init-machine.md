---
pr: 4178
title: "fix: remove document init machine"
date: 2026-06-18
area: "repo"
crates: []
paths:
  - "docker-compose.yml"
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
  - "js/app/packages/block-md/component/Block.tsx"
  - "js/app/packages/block-md/component/MarkdownCollabProvider.tsx"
  - "js/app/packages/core/collab/document-init-machine.test.ts"
  - "js/app/packages/core/collab/document-init-machine.ts"
  - "js/app/packages/core/collab/engine.ts"
  - "js/app/packages/core/collab/logger.ts"
  - "js/app/packages/core/collab/manager-integration.test.ts"
  - "js/app/packages/core/collab/manager.ts"
  - "js/app/packages/core/collab/snapshot-store.ts"
  - "js/app/packages/core/collab/testing.ts"
  - "js/app/packages/core/collab/wal.ts"
  - "js/app/packages/service-clients/service-sync/source.ts"
  - "rust/sync-service/justfile"
  - "rust/sync-service/wrangler.toml"
severity: user-facing
source: backfilled
---

# fix: remove document init machine

[#4178](https://github.com/macro-inc/macro/pull/4178), merged 2026-06-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fix a bug a teammate had where you would create a document, edit it a lot, then go back to the document, and the changes were "gone".

This is related to applying shallow shapshots on top of each other, which does nothing. Now we just load the first snapshot that we are able to obtain, and explicitly request updates that have happened since then.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/core/collab/document-init-machine.test.ts`
- `js/app/packages/core/collab/manager-integration.test.ts`

## Prior art

_not recorded_
