---
pr: 9257
title: "fix(sync): stop reopened markdown docs from silently dropping edits"
date: 2026-11-02
area: "sync"
crates:
  - "collaboration"
  - "web"
paths:
  - "apps/web/src/features/drive-view/components/FileDetail.tsx"
  - "apps/web/src/features/drive-view/views/MarkdownDetail.tsx"
  - "docs/architecture/sync-router.md"
  - "packages/collaboration/src/sync-service/router.ts"
severity: user-facing
source: enriched
---

# fix(sync): stop reopened markdown docs from silently dropping edits

[#9257](https://github.com/macro-inc/macro/pull/9257), merged 2026-11-02.

## Symptom

Reopening a Markdown document in Drive or Tasks could stop local edits from reaching collaborators until a page reload.

## Root cause

The view leaked its sync source. A reopen reused the leaked gateway socket, and the new source did not receive the initial sync packet sent once per downstream connection.

## Fix

`FileDetailLoadGate` disposes loaded resources that can no longer render, and `MarkdownDetail.tsx` supplies sync cleanup. `SyncRouterTransport` gives each caller an owned socket that can receive initial state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
