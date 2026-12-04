---
pr: 6880
title: "fix(md): keep draft comment marks out of the shared document"
date: 2026-09-23
area: "md"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/features/block-md/comments/draftCommentMarkSync.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/CollabProvider.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/reconcile.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/comments/commentPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils.ts"
  - "packages/lexical-core/nodes/CommentNode.ts"
severity: user-facing
source: backfilled
---

# fix(md): keep draft comment marks out of the shared document

[#6880](https://github.com/macro-inc/macro/pull/6880), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Draft marks now exist only in the editor that created them, so no cleanup is needed.

- **Outbound:** `loroSyncState` and the legacy DSS `cleanState` replace each draft mark with its content (`stripDraftCommentMarks` in `lexical-core`'s `CommentNode.ts`). Collaborators and storage only ever see the text. Posting a comment flips `isDraft` off, and the committed mark syncs as before.
- **Inbound:** `$reconcileLexicalState` diffs the local tree against the shared state by node id, so it has to see the same structure on both sides. It lifts the local draft out of the live tree (`$liftDraftCommentMarks`), reconciles the stripped old and new states, then wraps the draft's surviving content again (`$restoreDraftCommentMarks`). The original mark node is reused, so the open composer keeps its anchor through remote edits. A draft whose text a peer deleted is dropped. If a peer's edit leaves the text in separate pieces, each piece gets its own mark.
- **Existing documents:** drafts already stored in the shared state are stripped when the editor loads, and on every inbound update. Once the collab editor starts, if it stripped any and the user can edit or comment, it syncs immediately. The mirror diffs the full state, so the next sync after that removes them from Loro, and every copy loses them. `initializeEditorWithState` strips them too, for non-collab surfaces.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/comments/draftCommentMarkSync.test.ts`

## Prior art

_not recorded_
