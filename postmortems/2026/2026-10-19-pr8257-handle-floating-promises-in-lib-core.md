---
pr: 8257
title: "fix(web): handle floating promises in lib/core"
date: 2026-10-19
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/comments/discussion/DiscussionInput.tsx"
  - "apps/web/src/lib/core/component/AI/component/debug/Attachment.tsx"
  - "apps/web/src/lib/core/component/AI/component/debug/HttpStream.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ChatInput.tsx"
  - "apps/web/src/lib/core/component/AI/component/message/AssistantMessage.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/open-tool-event.ts"
  - "apps/web/src/lib/core/component/AI/util/instructions.ts"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/ItemPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/MarkdownShell.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/buildHandleFromConfig.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/CollabProvider.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/BlockLink.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ChannelMessageThreadCard.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentCard.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownVideo.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/paste/usePasteNode.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/FloatingLinkMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/directive/floatWithSelection.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/editing/entityDrop.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/editing/registerMarkdownEditing.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/checkbox-to-task/checkboxToTaskPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/media/mediaPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/mentions/mentionsPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils/fileUploadUtils.ts"
  - "apps/web/src/lib/core/component/References.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
  - "apps/web/src/lib/core/constant/SettingsState.test.tsx"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/core/cross-tab/tab-leader.ts"
  - "apps/web/src/lib/core/heic/workerPool.ts"
  - "apps/web/src/lib/core/internal/BlockLoader.tsx"
  - "apps/web/src/lib/core/internal/trackBlockOpened.ts"
  - "apps/web/src/lib/core/messages/create-message-composer.ts"
  - "apps/web/src/lib/core/signal/mention.ts"
  - "apps/web/src/lib/core/util/cache.ts"
  - "apps/web/src/lib/core/util/channels.ts"
  - "apps/web/src/lib/core/util/create.ts"
  - "apps/web/src/lib/core/util/upload.ts"
  - "apps/web/src/lib/core/util/uploadFile.ts"
severity: user-facing
source: backfilled
---

# fix(web): handle floating promises in lib/core

[#8257](https://github.com/macro-inc/macro/pull/8257), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

`apps/web` has 593 `typescript/no-floating-promises` violations. A rejection from a dropped promise becomes an unhandled rejection. One recent case was the PDF location restore rejecting with "timed out". We want them fixed rather than suppressed, and then enforced by lint. The fixes are split by area so each PR is reviewable. This PR is 1 of 4, and the lint-enabling PR merges after all of them.

This PR fixes the 105 violations in `apps/web/src/core` (43 files).

## Fix

Each violation is fixed using this order of preference:

1. `await` or `return` it when the caller is already async or can propagate the promise.
2. For a deliberate fire-and-forget that can reject, end it with one `.catch` that reports through `Telemetry.error` (`@macro-inc/observability`) or the feature's existing toast.
3. Use `void` only when the promise provably can't reject or handles its own errors. Examples: TanStack `invalidateQueries`/`cancelQueries` (`.catch(noop)` internally), Solid resource `refetch`, and helpers that try/catch internally.

Counts in this PR: `await` 11, `return` 1, `.catch` 34, `void` 57, restructured 2.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/constant/SettingsState.test.tsx`

## Prior art

_not recorded_
