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
source: enriched
---

# fix(web): handle floating promises in lib/core

[#8257](https://github.com/macro-inc/macro/pull/8257), merged 2026-10-19.

## Symptom

A PDF location restore timeout could surface as an unhandled promise rejection.

## Root cause

Core web callbacks dropped promises from asynchronous helpers without propagating them or attaching rejection handlers.

## Fix

The affected code under `apps/web/src/lib/core/` awaits or returns promises where callers can handle them. Other callbacks, including those in `DiscussionInput.tsx` and `AssistantMessage.tsx`, report rejections through telemetry or a feature toast.

## How it was found

The PR body cites a location restore timeout and a lint inventory of 105 floating promises in this area.

## Prevention

`apps/web/src/lib/core/constant/SettingsState.test.tsx` is updated alongside the promise handling changes.

## Prior art

None found.
