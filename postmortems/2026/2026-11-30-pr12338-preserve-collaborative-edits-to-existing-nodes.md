---
pr: 12338
title: "fix(md): preserve collaborative edits to existing nodes"
date: 2026-11-30
area: "md"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/reconcile.test.ts"
  - "docs/agent-guide/documents.md"
  - "packages/lexical-core/AGENTS.md"
  - "packages/lexical-core/nodes/AgentSessionMentionNode.ts"
  - "packages/lexical-core/nodes/AwaitNode.ts"
  - "packages/lexical-core/nodes/BookingLinkMentionNode.ts"
  - "packages/lexical-core/nodes/ContactMentionNode.ts"
  - "packages/lexical-core/nodes/DatabaseQueryNode.ts"
  - "packages/lexical-core/nodes/DiffInsertNode.ts"
  - "packages/lexical-core/nodes/DiffNode.ts"
  - "packages/lexical-core/nodes/DocumentMentionNode.ts"
  - "packages/lexical-core/nodes/EquationNode.ts"
  - "packages/lexical-core/nodes/GroupMentionNode.ts"
  - "packages/lexical-core/nodes/HtmlRenderNode.ts"
  - "packages/lexical-core/nodes/PasteNode.ts"
  - "packages/lexical-core/nodes/PullRequestMentionNode.ts"
  - "packages/lexical-core/nodes/SnapshotNode.ts"
  - "packages/lexical-core/nodes/TagMentionNode.ts"
  - "packages/lexical-core/nodes/UnknownMentionNode.ts"
  - "packages/lexical-core/nodes/UserMentionNode.ts"
  - "packages/lexical-core/nodes/databaseQueryData.ts"
  - "packages/lexical-core/tests/database-query.test.ts"
severity: user-facing
source: backfilled
---

# fix(md): preserve collaborative edits to existing nodes

[#12338](https://github.com/macro-inc/macro/pull/12338), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

When a collaborator edits an existing Markdown node, the receiving editor reconciles it in place. Node classes that inherited Lexical's base JSON updater kept their old content, so the receiving editor could save over the collaborator's change on its next edit.

## Fix

- Apply saved fields to existing mention, equation, HTML, database-answer, paste, snapshot, suggestion, and placeholder nodes.
- Keep viewer-resolved mention labels, tag metadata, and ID-backed pull request URLs local. Preserve URL-only references and shared expansion choices.
- Exercise an equation edit across two browser clients, a second edit in the same paragraph, and reload from the shared room.

Created with GPT-6.2 Sol in Codex.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/collaboration/reconcile.test.ts`
- `packages/lexical-core/tests/database-query.test.ts`

## Prior art

_not recorded_
