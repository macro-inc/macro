---
pr: 5196
title: "fix(ai): fix ask ai, invisible explicit attachments"
date: 2026-07-27
area: "ai"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-chat/client.ts"
  - "apps/web/src/features/block-chat/component/Chat.tsx"
  - "apps/web/src/features/chat/ChatWithAgentButton.test.ts"
  - "apps/web/src/features/chat/ChatWithAgentButton.tsx"
  - "apps/web/src/features/chat/SoupChatInput.tsx"
  - "apps/web/src/features/home/home.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ChatAttachMenu.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ChatInput.tsx"
  - "apps/web/src/lib/core/component/AI/component/message/EditableChatMessage.tsx"
  - "apps/web/src/lib/core/component/AI/component/message/UserMessage.tsx"
  - "apps/web/src/lib/core/component/AI/component/message/userMessageAttachments.test.ts"
  - "apps/web/src/lib/core/component/AI/component/message/userMessageAttachments.ts"
  - "apps/web/src/lib/core/component/AI/hook/useEntityDropAttachment.ts"
  - "apps/web/src/lib/core/component/AI/signal/attachment.ts"
  - "apps/web/src/lib/core/component/AI/types/attachment.ts"
  - "apps/web/src/lib/core/component/AI/util/chatAttachmentMention.ts"
  - "apps/web/src/lib/core/component/AI/util/uploadToChat.ts"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/mentions/mentionsPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/tests/mentionCallbacks.test.ts"
severity: user-facing
source: enriched
---

# fix(ai): fix ask ai, invisible explicit attachments

[#5196](https://github.com/macro-inc/macro/pull/5196), merged 2026-07-27.

## Symptom

Explicit Ask AI attachments could be invisible in the composer, and removing a mention could leave the entity attached.

## Root cause

Attachment state and the editor's mention nodes did not stay synchronized across insertion and deletion.

## Fix

`ChatWithAgentButton.tsx` and `Chat.tsx` use attachment mentions to display explicitly attached entities. Chat, Soup, and home composer callbacks remove the corresponding attachment when the mention is deleted.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/chat/ChatWithAgentButton.test.ts`, `apps/web/src/lib/core/component/AI/component/message/userMessageAttachments.test.ts`, and `apps/web/src/lib/core/component/LexicalMarkdown/tests/mentionCallbacks.test.ts` cover attachment mentions and their handling.

## Prior art

None found.
