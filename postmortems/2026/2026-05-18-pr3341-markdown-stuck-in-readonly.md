---
pr: 3341
title: "fix(mobile): markdown stuck in readonly"
date: 2026-05-18
area: "mobile"
crates: []
paths:
  - "js/app/packages/block-md/component/MarkdownCollabProvider.tsx"
  - "js/app/packages/core/collab/engine.ts"
severity: user-facing
source: enriched
---

# fix(mobile): markdown stuck in readonly

[#3341](https://github.com/macro-inc/macro/pull/3341), merged 2026-05-18.

## Symptom

Markdown collaboration could remain read-only after edit or comment access became available.

## Root cause

The provider passed a one-time boolean to `createSyncEngine` in `js/app/packages/core/collab/engine.ts`.

## Fix

Pass a permission-derived accessor from `js/app/packages/block-md/component/MarkdownCollabProvider.tsx`. Evaluate the accessor at the read-only check inside the engine.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
