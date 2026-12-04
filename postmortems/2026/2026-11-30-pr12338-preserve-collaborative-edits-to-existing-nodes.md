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
source: enriched
---

# fix(md): preserve collaborative edits to existing nodes

[#12338](https://github.com/macro-inc/macro/pull/12338), merged 2026-11-30.

## Symptom

An edit to an existing Markdown node could be lost on a collaborator's next save.

## Root cause

The reconciler updated nodes in place, but classes inheriting the base Lexical JSON updater did not apply their editable serialized fields.

## Fix

Override `updateFromJSON` for the affected nodes in `packages/lexical-core/nodes`. Apply shared fields while preserving viewer-resolved metadata locally.

## How it was found

_not recorded_

## Prevention

The Lexical Markdown collaboration `reconcile.test.ts` and `browser-test/canvas-viewport.browser.e2e.ts` cover in-place changes and a two-client equation edit surviving a later edit and reload.

## Prior art

None found.
