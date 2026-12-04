---
pr: 9576
title: "fix(comments): stop commenter sessions writing the shared document"
date: 2026-11-04
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-md/comments/MessageCommentsProvider.tsx"
  - "apps/web/src/features/block-md/comments/browser-test/collab.tsx"
  - "apps/web/src/features/block-md/component/MarkdownCollabProvider.tsx"
  - "apps/web/src/features/projects/project-description.tsx"
  - "apps/web/src/lib/core/collab-surface/CollabMarkdownEditor.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/CollabProvider.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/large-undo.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/fixture.tsx"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(comments): stop commenter sessions writing the shared document

[#9576](https://github.com/macro-inc/macro/pull/9576), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Commenters could not post inline comments on many documents. Pressing **Comment** opened the composer, but posting spun and failed, and the draft highlight stayed. Selecting other text and pressing **Comment** again then did nothing, because the failed draft still held the composer.

A commenter's editor syncs state it derives on its own into Loro, such as the document metadata or the search text that no editor has stored yet. The sync service accepts only comment marks from a commenter, so it never acknowledges that update. The WAL stays dirty, and every comment publication flushes first, so every one of them fails. Documents that no editor has opened since they were created (agent-made, imported, or server-created ones) are affected every time.

## Fix

- `CollabProvider` treats any session without edit access as read-only and writes nothing from it to Loro. Comment marks already publish from a separate staged peer (#9479). The `canComment` prop it no longer reads is removed from its callers.
- Only an editor's session removes a deleted comment's mark. Other sessions already hide the highlight, and an editor's session removes the mark when it next loads.
- The collaboration browser fixture now refuses a commenter's non-comment updates, as sync-service does. Its commenter cases failed before this change and pass with it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/comments/browser-test/collab.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/large-undo.tsx`

## Prior art

_not recorded_
