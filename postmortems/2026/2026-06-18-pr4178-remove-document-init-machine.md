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
source: enriched
---

# fix: remove document init machine

[#4178](https://github.com/macro-inc/macro/pull/4178), merged 2026-06-18.

## Symptom

Edits to a newly created document could appear missing when the user returned to it.

## Root cause

The initialization flow could apply shallow Loro snapshots on top of one another. A later snapshot did not apply the changes needed after the initial snapshot.

## Fix

`Block.tsx` and the Loro manager accept the first available snapshot, then request updates since that snapshot. The diff removes `core/collab/document-init-machine.ts` and adds initialization diagnostics in `MarkdownCollabProvider.tsx`.

## How it was found

A user reported creating and extensively editing a document, then seeing the changes disappear on return.

## Prevention

The Loro initialization flow accepts only one seed snapshot and requests subsequent changes as updates.

## Prior art

None found.
