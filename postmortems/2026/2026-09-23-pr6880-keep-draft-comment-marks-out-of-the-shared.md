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
source: enriched
---

# fix(md): keep draft comment marks out of the shared document

[#6880](https://github.com/macro-inc/macro/pull/6880), merged 2026-09-23.

## Symptom

Leaving a document mid-comment could save the draft highlight, show it to collaborators, and include it in exports.

## Root cause

Lexical draft `CommentNode` marks were synchronized like committed edits. Their removal depended on an effect in the original editor session.

## Fix

`packages/lexical-core/nodes/CommentNode.ts` provides helpers to strip draft wrappers without losing text. `CollabProvider.tsx`, `collaboration/reconcile.ts`, and `utils.ts` strip shared drafts, preserve the current editor's draft locally during reconciliation, and still sync committed marks.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-md/comments/draftCommentMarkSync.test.ts` adds regression coverage for draft mark handling.

## Prior art

- [#4736](https://github.com/macro-inc/macro/pull/4736): The PR body identifies this as the point after which the old draft cleanup had no callers.
