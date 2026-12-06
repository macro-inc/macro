---
pr: 2685
title: "fix(md): potentially fix md comment clone bug"
date: 2026-04-20
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/component/MarkdownCollabProvider.tsx"
  - "js/app/packages/block-md/definition.ts"
  - "js/app/packages/core/component/LexicalMarkdown/collaboration/reconcile.ts"
  - "js/app/packages/lexical-core/plugins/peerIdPlugin.ts"
severity: user-facing
source: enriched
---

# fix(md): potentially fix md comment clone bug

[#2685](https://github.com/macro-inc/macro/pull/2685), merged 2026-04-20.

## Symptom

_not recorded_

## Root cause

`MarkdownCollabProvider.tsx` did not exclude per-peer ownership updates from collaboration sync, and the peer ID plugin could defer their application.

## Fix

Skip updates tagged `LOCAL_STATUS_TAG` in the collaboration provider and flush those updates synchronously in `peerIdPlugin.ts`. Declare the optional `ids` list in the Markdown Loro schema.

## How it was found

_not recorded_

## Prevention

Document the invariant in `MarkdownCollabProvider.tsx` and `peerIdPlugin.ts` that a local ownership update cannot change node content because the provider skips its sync.

## Prior art

None found.
