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
source: enriched
---

# fix(comments): stop commenter sessions writing the shared document

[#9576](https://github.com/macro-inc/macro/pull/9576), merged 2026-11-04.

## Symptom

Posting an inline comment as a commenter could spin and fail, then leave a stale draft highlight and an unusable composer.

## Root cause

A commenter session wrote derived document state to Loro. The sync service rejected those writes, leaving the WAL dirty and preventing the publish path from flushing.

## Fix

The collaboration provider makes sessions without edit access read-only for Loro writes. The comment flow avoids depending on commenter WAL writes when publishing.

## How it was found

_not recorded_

## Prevention

The document comments browser collaboration fixture in `comments/browser-test/collab.tsx` is updated for the read-only model.

## Prior art

- [#9479](https://github.com/macro-inc/macro/pull/9479): Staged inline anchors before comment publication.
