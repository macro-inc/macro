---
pr: 6787
title: "fix(messages): offer people in every document composer's mention menu"
date: 2026-09-22
area: "messages"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/comments/CommentThreadDrawer.tsx"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/InlineMessageEditor.tsx"
  - "apps/web/src/features/channel/Channel/UnifiedEditInput.tsx"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/tests/input-slots.test.tsx"
  - "apps/web/src/features/channel/Message/ChannelMessage.tsx"
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
  - "apps/web/src/features/channel/Thread/ThreadReplyChannelInput.tsx"
  - "apps/web/src/features/channel/Thread/ThreadReplyList.tsx"
  - "apps/web/src/features/channel/Thread/types.ts"
  - "apps/web/src/features/channel/use-message-participants.ts"
  - "apps/web/src/lib/core/comments/Thread.test.tsx"
  - "apps/web/src/lib/core/comments/Thread.tsx"
  - "apps/web/src/lib/core/messages/DocumentConversation.test.tsx"
  - "apps/web/src/lib/core/messages/DocumentConversation.tsx"
  - "apps/web/src/lib/queries/contacts/contacts.ts"
severity: user-facing
source: backfilled
---

# fix(messages): offer people in every document composer's mention menu

[#6787](https://github.com/macro-inc/macro/pull/6787), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Typing `@` in a comment reply on a document offered Documents, Agents and Tasks, Channels and Emails, but no People section, so a teammate could not be mentioned from a reply. The document-level composer on the same document did show People. This is the second instance of one bug: the mention typeahead is built from the participants a composer hands `ChannelInput` plus bots, and the earlier fix taught only the three composers that construct a `ChannelInput` directly (discussion root, margin draft, mobile pinned reply) to pass the workspace contacts. The reply composer inside a thread resolved participants itself, keyed on a channel id it does not have on a document, and the edit composer read them from a prop nothing passed outside `Channel`.

Rather than teach a fourth and fifth call site, the shared input now resolves them. `ChannelInput` already falls back to its `parent`'s bots when a caller supplies none; it now does the same for people, through a new `useMessageParticipants(parent)` that mirrors `useMessageBotMentionUsers(parent)` — a channel's participants for a channel parent, the workspace contacts for a document parent, which is the source the legacy comment input used and what the document-level composer was already passing. Every composer on a document parent — root, thread reply, margin draft, pinned mobile reply, edit — now offers the same People section, and the explicit passes at the three call sites are gone because they were saying what the input now derives.

That makes the `participants` prop-drill from `ChannelThread` through `ChannelMessage` into `MessageEditorContent` dead weight: it existed only to reach the edit composer, and it is the path a document reply lost its people on, so it is removed. The one behaviour change outside documents is that channel composers which passed nothing — the standalone thread's edit composer — now suggest the channel's participants instead of only agents and bots. Channel composers that did pass a list are untouched, and the channel case is covered by a test asserting a channel composer offers its participants and not the workspace contacts.

The tests live at the seam the people are now threaded through: `input-slots.test.tsx` renders `ChannelInput` and the real document reply composer and asserts the mention-user list the typeahead builds its People bucket from (the bucket renders only when that list is non-empty). A composer that loses its people fails there rather than shipping. Asserting the rendered "People" heading itself would mean standing up a real Lexical editor and its typeahead in jsdom, which the suite does not do anywhere.

`useContacts` grew an `enabled` accessor so a channel parent, which never shows the workspace contacts, does not fetch them either — the guard `useChannelParticipantsQuery` already has for an empty channel id. Every existing caller keeps the default.

Deliberately left out: the workspace contacts are a coarser set than a document's collaborators, and a docu

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/6787)._

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/tests/input-slots.test.tsx`
- `apps/web/src/lib/core/comments/Thread.test.tsx`
- `apps/web/src/lib/core/messages/DocumentConversation.test.tsx`

## Prior art

_not recorded_
