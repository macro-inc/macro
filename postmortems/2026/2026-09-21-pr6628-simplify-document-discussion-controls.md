---
pr: 6628
title: "fix(comments): simplify document discussion controls"
date: 2026-09-21
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/DocumentDiscussion.tsx"
  - "apps/web/src/features/block-md/component/MessageDocumentDiscussion.test.tsx"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/lib/core/comments/Thread.tsx"
  - "apps/web/src/lib/core/messages/DocumentConversation.test.tsx"
  - "apps/web/src/lib/core/messages/DocumentConversation.tsx"
  - "apps/web/src/lib/core/messages/MessageThread.test.tsx"
  - "apps/web/src/lib/core/messages/MessageThread.tsx"
  - "apps/web/src/lib/queries/messages/keys.ts"
  - "apps/web/src/lib/queries/messages/references.ts"
  - "apps/web/src/lib/queries/messages/tests/references.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/messages.ts"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: backfilled
---

# fix(comments): simplify document discussion controls

[#6628](https://github.com/macro-inc/macro/pull/6628), merged 2026-09-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Strips the document thread's header band down to nothing and fixes the composer nesting underneath it. Frontend only.

**Resolve is gone.** The header gave its most prominent slot to Resolve/Reopen and a "Resolved" label, for a state nobody sets: no live thread on dev is resolved (0 of 2,383), five of 7,180 are on prod, and the legacy document comment UI never offered the action at all. This removes the UI only — the `resolved` field on thread state, the PATCH endpoint that writes it, the Rust side, and the importer's projection are untouched, so the five prod rows keep their meaning.

**Delete discussion is gone too.** It started as a trash icon with a tooltip, but a thread-level delete does not earn a permanent row above every thread in the margin: the icon was 24px in a 302px band, so 41px of card height went to roughly 92% empty space before the first message. Deleting a discussion is moving onto the root message's own delete in a follow-up PR, so the control comes out now rather than being restyled twice. `createDeleteMessageConfirmation` returns to its message-only shape, and `canManage` goes with it: the gate was its only reader, so the prop and the document-ownership it carried through `DocumentDiscussion` → `DocumentConversation` → `MessageThread` and `comments/Thread` are gone too. The follow-up reintroduces whatever permission the root-message delete needs; message-level edit and delete already read `isDocumentOwner()` straight off `CommentsContext` in `comments/MessageTopRow.tsx`, which is probably where the thread-level check wants to live.

With both controls removed the document thread renders no header at all, so the card now starts at its own padding.

**The composer no longer draws a card inside the thread card.** In the document margin the thread card supplies the border, background and rounding, and `ChannelInput` was adding its own `ComposerSurface` chrome on top, so an open comment draft read as a box inside a box. The duplication is at the composer level — the margin card is right for a thread with content, and the drawer and channel composers need their surface — so `ChannelInput` gains a `flat` mode that drops the surface, and `Thread` (the floating margin card) turns it on for its draft. `flat` also carries `w-full`: `ComposerSurface` stretches itself via `size-full`, and a bare div inside the margin's centering flex host would otherwise collapse to its content width. The touch comment drawer and every channel composer keep their surface.

**The channel mentions section is removed.** It shipped as scaffolding: a native `<input type="checkbox">`, an underlined `From <channel name>` link that read "From Channel conversation" for any channel without a name (a DM, or an unnamed private channel), and its own loading, error and empty states. It is coming back behind a PostHog flag in its own PR, so it leaves here rather than getting restyled twice. Frontend only — the references endpoint, its Rust handler and the generated cli

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/6628)._

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/MessageDocumentDiscussion.test.tsx`
- `apps/web/src/lib/core/messages/DocumentConversation.test.tsx`
- `apps/web/src/lib/core/messages/MessageThread.test.tsx`
- `apps/web/src/lib/queries/messages/tests/references.test.ts`

## Prior art

_not recorded_
