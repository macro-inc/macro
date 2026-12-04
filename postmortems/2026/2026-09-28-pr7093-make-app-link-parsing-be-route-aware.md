---
pr: 7093
title: "fix(mentions): make app link parsing be route aware"
date: 2026-09-28
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/split-router/mention-links.ts"
  - "apps/web/src/components/app/split-layout/tests/app-route-search.test.ts"
  - "apps/web/src/features/agents-view/components/ChatComposer.test.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/agents-view/route.tsx"
  - "apps/web/src/features/block-agent/ui/AgentInput.test.tsx"
  - "apps/web/src/features/block-agent/ui/AgentInput.tsx"
  - "apps/web/src/features/block-automation/component/AutomationPromptEditor.tsx"
  - "apps/web/src/features/block-canvas/component/nodes/TextBox.tsx"
  - "apps/web/src/features/block-canvas/signal/clipboard.ts"
  - "apps/web/src/features/block-channel/component/Compose.tsx"
  - "apps/web/src/features/block-chat/component/Chat.tsx"
  - "apps/web/src/features/block-md/component/ComposeSkill.tsx"
  - "apps/web/src/features/block-md/component/ComposeTask.tsx"
  - "apps/web/src/features/block-md/component/InstructionsEditor.tsx"
  - "apps/web/src/features/block-md/component/MarkdownEditor.tsx"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "apps/web/src/features/block-spreadsheet/spreadsheet-mentions.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.tsx"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channels-view/route.tsx"
  - "apps/web/src/features/chat/SoupChatInput.test.tsx"
  - "apps/web/src/features/chat/SoupChatInput.tsx"
  - "apps/web/src/features/drive-view/route.tsx"
  - "apps/web/src/features/email-compose/views/compose-body.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/email-view/route.tsx"
  - "apps/web/src/features/home/home-chat-input.test.tsx"
  - "apps/web/src/features/home/home-chat-input.tsx"
  - "apps/web/src/features/home/route.tsx"
  - "apps/web/src/features/projects/project-description.tsx"
  - "apps/web/src/features/reviews-view/route.tsx"
  - "apps/web/src/features/settings/components/instructions-editor.tsx"
  - "apps/web/src/features/sharing/ios-share-sheet/IosShareSheet.tsx"
  - "apps/web/src/features/tasks-view/route.tsx"
  - "apps/web/src/lib/constants/block-registry.ts"
  - "apps/web/src/lib/core/block.ts"
  - "apps/web/src/lib/core/collab-surface/CollabMarkdownEditor.tsx"
  - "apps/web/src/lib/core/collab-surface/debug/CollabSurfaceDemoPage.tsx"
  - "apps/web/src/lib/core/comments/Inputs.tsx"
  - "apps/web/src/lib/core/comments/discussion/DiscussionInput.tsx"
  - "apps/web/src/lib/core/comments/discussion/configured-discussion-markdown-editor.ts"
  - "apps/web/src/lib/core/component/AI/component/input/ChatInput.model.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/message/EditableChatMessage.tsx"
  - "apps/web/src/lib/core/component/ForwardToChannel.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/MarkdownConfigBuilder.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/buildHandleFromConfig.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/types.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/MarkdownTextarea.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/text-paste/textPastePlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/text-paste/textPastePlugin.ts"
  - "apps/web/src/lib/core/messages/configured-message-editor.ts"
  - "apps/web/src/lib/split-router/README.md"
  - "apps/web/src/lib/split-router/index.ts"
  - "apps/web/src/lib/split-router/routes.ts"
  - "apps/web/src/lib/split-router/solid.tsx"
  - "apps/web/src/lib/split-router/tests/routes.test.ts"
  - "apps/web/src/lib/split-router/types.ts"
  - "docs/AGENT_GUIDE/documents.md"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(mentions): make app link parsing be route aware

[#7093](https://github.com/macro-inc/macro/pull/7093), merged 2026-09-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/app-route-search.test.ts`
- `apps/web/src/features/agents-view/components/ChatComposer.test.tsx`
- `apps/web/src/features/block-agent/ui/AgentInput.test.tsx`
- `apps/web/src/features/chat/SoupChatInput.test.tsx`
- `apps/web/src/features/home/home-chat-input.test.tsx`
- `apps/web/src/lib/core/component/AI/component/input/ChatInput.model.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/text-paste/textPastePlugin.test.ts`
- `apps/web/src/lib/split-router/tests/routes.test.ts`

## Prior art

_not recorded_
