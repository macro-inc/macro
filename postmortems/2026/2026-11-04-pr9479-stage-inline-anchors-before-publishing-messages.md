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
source: enriched
---

# fix(comments): stage inline anchors before publishing messages

[#9479](https://github.com/macro-inc/macro/pull/9479), merged 2026-11-04.

## Symptom

An inline comment could save with a highlight that other readers could not see. Draft wrappers could also disturb later text edits.

## Root cause

The message write did not wait for the shared highlight to succeed, and draft ranges altered the shared editor tree.

## Fix

Keep draft ranges as CRDT cursors and display them outside the tree. Stage and validate the comment update separately, then create the message after acknowledgement. Deploy worker support before the frontend.

## How it was found

_not recorded_

## Prevention

Cover drafts and posting in `apps/web/src/features/block-md/comments/browser-test/` and validation in `services/sync-service/tests/comment_marks.test.ts`.

## Prior art

None found.
