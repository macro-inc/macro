---
pr: 11273
title: "fix(markdown): stop opening an old document from counting as an edit"
date: 2026-11-18
area: "markdown"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/document-metadata/documentMetadataPlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/document-metadata/documentMetadataPlugin.ts"
severity: user-facing
source: backfilled
---

# fix(markdown): stop opening an old document from counting as an edit

[#11273](https://github.com/macro-inc/macro/pull/11273), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

`documentMetadataPlugin` stamped the current version into the document root, in a follow-up update, after any update that mutated nodes. Loading a stored document makes such updates: `initializeEditorWithVersionedState` re-applies the stored metadata and initializes node ids and ownership. The follow-up landed after `CollabProvider` had started syncing, so it reached the shared document as the viewer's edit, and sync-service records that like any other edit.

## Fix

- The stamp moves from that follow-up update into the root node's transform. Lexical runs the root transform last in every update that changes the document, so the version is part of the same update, and the same Loro write, as the edit that needs it; before, it reached peers one write after the edit.
- The transform skips updates that load the stored state (`load-state`, added where the stored metadata is written to the root), apply a collaborator's change (`collaboration`), or record per-peer status (`local-status`). None of them is written to the shared document on its own. Every other update, a person's edit or code that rewrites loaded content, carries the stamp.
- Lexical keeps the tags of an update that only moves the selection for the next update, so nothing is skipped by a tag that can sit on a selection-only update: the caret restore after a remote change (`collab-selection`) is not skipped, and loading tags only the update that writes the root. When the caret restore or node-id initialization does change nodes, it assigns ids, which were already written on open before this change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/document-metadata/documentMetadataPlugin.test.ts`

## Prior art

_not recorded_
