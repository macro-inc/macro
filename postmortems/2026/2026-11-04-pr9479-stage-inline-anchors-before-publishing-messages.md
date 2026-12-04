---
pr: 9479
title: "fix(comments): stage inline anchors before publishing messages"
date: 2026-11-04
area: "comments"
crates:
  - "agent_harness_service"
  - "collaboration"
  - "sync-service"
  - "web"
paths:
  - ".github/workflows/deploy_on_push.yml"
  - ".github/workflows/deploy_sync_service.yml"
  - ".github/workflows/release-production.yml"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-md/comments/LocalCommentDraft.tsx"
  - "apps/web/src/features/block-md/comments/MessageCommentsProvider.test.tsx"
  - "apps/web/src/features/block-md/comments/MessageCommentsProvider.tsx"
  - "apps/web/src/features/block-md/comments/browser-test/collab.browser.e2e.ts"
  - "apps/web/src/features/block-md/comments/browser-test/collab.html"
  - "apps/web/src/features/block-md/comments/browser-test/collab.tsx"
  - "apps/web/src/features/block-md/comments/browser-test/drafts.browser.e2e.ts"
  - "apps/web/src/features/block-md/comments/browser-test/drafts.html"
  - "apps/web/src/features/block-md/comments/browser-test/drafts.tsx"
  - "apps/web/src/features/block-md/comments/browser-test/playwright.config.ts"
  - "apps/web/src/features/block-md/comments/commentMarkCleanup.test.ts"
  - "apps/web/src/features/block-md/comments/commentMarkCleanup.ts"
  - "apps/web/src/features/block-md/comments/commentOperations.ts"
  - "apps/web/src/features/block-md/comments/commentType.ts"
  - "apps/web/src/features/block-md/comments/draftCommentMarkSync.test.ts"
  - "apps/web/src/features/block-md/comments/messageCommentOperations.ts"
  - "apps/web/src/features/block-md/comments/publishCommentMark.ts"
  - "apps/web/src/features/block-md/component/CommentButton.tsx"
  - "apps/web/src/features/block-md/component/FormatTools.tsx"
  - "apps/web/src/features/block-md/component/MarkdownPopup.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/CollabProvider.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/flush.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/comments/commentPlugin.ts"
  - "apps/web/src/lib/core/messages/EntityConversation.test.tsx"
  - "apps/web/src/lib/core/messages/EntityConversation.tsx"
  - "apps/web/src/lib/core/messages/MessageLoadError.tsx"
  - "apps/web/src/lib/core/messages/MessageThread.tsx"
  - "apps/web/src/lib/queries/messages/keys.ts"
  - "apps/web/src/lib/queries/messages/posted-comment.test.ts"
  - "apps/web/src/lib/queries/messages/posted-comment.ts"
  - "docs/agent-guide/documents.md"
  - "packages/collaboration/src/collab/manager-integration.test.ts"
  - "packages/collaboration/src/collab/manager.ts"
  - "packages/collaboration/src/collab/source.ts"
  - "packages/collaboration/src/sync-service/generated/schema.bop"
  - "packages/collaboration/src/sync-service/generated/schema.ts"
  - "packages/collaboration/src/sync-service/source.test.ts"
  - "packages/collaboration/src/sync-service/source.ts"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/code_mode.rs"
  - "services/sync-service/AGENTS.md"
  - "services/sync-service/README.md"
  - "services/sync-service/bebop-schema/src/generated.rs"
  - "services/sync-service/bebop-schema/src/lib.rs"
  - "services/sync-service/bebop/generated/schema.ts"
  - "services/sync-service/bebop/schema.bop"
  - "services/sync-service/justfile"
  - "services/sync-service/scripts/check-deploy-secrets.mjs"
  - "services/sync-service/src/socket/protocol.rs"
  - "services/sync-service/tests/check-deploy-secrets.test.ts"
  - "services/sync-service/tests/comment_marks.test.ts"
  - "services/sync-service/tests/utils.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_on_push.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_on_push/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_sync_service.rs"
severity: user-facing
source: backfilled
---

# fix(comments): stage inline anchors before publishing messages

[#9479](https://github.com/macro-inc/macro/pull/9479), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Inline comment messages could save while their highlights were rejected by sync-service, leaving threads invisible to other readers. Draft wrappers also changed shared text structure before posting, so rejected updates could misplace later edits. Focus loss and overlapping ranges could prevent another composer from opening.

## Fix

Collaborative drafts retain CRDT cursors and draw an overlay outside the document tree. Posting flushes pending text, catches up missing server history, stages the highlight on a separate peer that retains cursor history, and waits for server acknowledgement before creating the message. The new comment-only frame validates document text for editors and commenters alike; rejected operations never enter the live editor's write-ahead log.

Dev and production pipelines deploy sync-service support for `PeerCommentUpdate` before publishing the frontend; web builds still run in parallel. The worker job waits out the default five-minute Durable Object code-update deferral before unblocking the frontend. Manual deployments must preserve that order and wait. Older workers refuse the new frame safely. The code-mode host change separately requires an agent_harness_service deployment.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/comments/MessageCommentsProvider.test.tsx`
- `apps/web/src/features/block-md/comments/browser-test/collab.browser.e2e.ts`
- `apps/web/src/features/block-md/comments/browser-test/collab.html`
- `apps/web/src/features/block-md/comments/browser-test/collab.tsx`
- `apps/web/src/features/block-md/comments/browser-test/drafts.browser.e2e.ts`
- `apps/web/src/features/block-md/comments/browser-test/drafts.html`
- `apps/web/src/features/block-md/comments/browser-test/drafts.tsx`
- `apps/web/src/features/block-md/comments/browser-test/playwright.config.ts`
- `apps/web/src/features/block-md/comments/commentMarkCleanup.test.ts`
- `apps/web/src/features/block-md/comments/draftCommentMarkSync.test.ts`
- `apps/web/src/lib/core/messages/EntityConversation.test.tsx`
- `apps/web/src/lib/queries/messages/posted-comment.test.ts`
- `packages/collaboration/src/collab/manager-integration.test.ts`
- `packages/collaboration/src/sync-service/source.test.ts`
- `services/sync-service/tests/check-deploy-secrets.test.ts`
- `services/sync-service/tests/comment_marks.test.ts`
- `services/sync-service/tests/utils.ts`

## Prior art

_not recorded_
