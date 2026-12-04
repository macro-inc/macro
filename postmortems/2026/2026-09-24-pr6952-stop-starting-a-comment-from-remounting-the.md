---
pr: 6952
title: "fix(comments): stop starting a comment from remounting the document"
date: 2026-09-24
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "apps/web/src/features/channel/use-channel-participants.test.tsx"
  - "apps/web/src/features/channel/use-channel-participants.ts"
severity: user-facing
source: backfilled
---

# fix(comments): stop starting a comment from remounting the document

[#6952](https://github.com/macro-inc/macro/pull/6952), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

**1. The click remounted the whole document (Chrome and Safari).** The draft composer is a `ChannelInput`. Its mention list calls `useChannelParticipants`, which gets an empty channel id on a document, so its query is disabled. The hook guarded `query.data` with `query.isLoading`, but a disabled query is pending without loading. The `data` read therefore went through solid-query's still-pending resource and suspended the `<Suspense>` wrapping `Notebook` in `MarkdownDocumentContent`. Solid emptied the `portal-scope` wrapper (`textContent = ''`) and re-appended the notebook inside the same click. The next layout read then rebuilt layout for the entire document from scratch. It also reset the scroll position whenever something measured while the content was detached. That is the jump to the top in the recording.

**2. WebKit sizes the text column from its content.** The notebook's text column is a flex item with `flex-basis: auto`. WebKit therefore computes the max-content width of its text. With long unbroken text split by a comment mark into separate inline elements, WebKit recomputes that slowly. Chromium is not affected.

## Fix

- `useChannelParticipants` gates its reads with the existing `queryReadyGate`, like `useMessageBotMentionUsers` and `useContacts` already do.
- The text column gets `basis-0`. It is the only in-flow flex item, with `grow` and `max-w-3xl`, so it resolves to the same width either way. The narrower comment layouts already used a zero basis via `flex-3`. The column's position and width were compared between builds at viewports of 800, 1100, 1360, 1700 and 2200 px, with no comment and with a draft open, and with short and empty content. Every case matched in Chromium and WebKit.
- `apps/web/AGENTS.md` said an `isLoading` check was enough to guard `query.data`. That is how this bug got in, so the rule now points to `queryReadyGate`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/use-channel-participants.test.tsx`

## Prior art

_not recorded_
