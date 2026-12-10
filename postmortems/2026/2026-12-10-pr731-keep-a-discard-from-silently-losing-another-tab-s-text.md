---
pr: 731
title: "fix(email-compose): keep a discard from silently losing another tab's text"
date: 2026-12-10
area: "email-compose"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/email.mdx"
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/context/email-form-inputs.ts"
  - "apps/web/src/features/email-compose/core/local-draft.ts"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/emptied-draft-delete.test.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-thread/context/email-thread-context.ts"
  - "apps/web/src/features/email-thread/primitives/discard-reply-draft.test.ts"
  - "apps/web/src/features/email-thread/primitives/discard-reply-draft.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.ts"
  - "apps/web/src/features/email-thread/primitives/thread-drafts.ts"
  - "apps/web/src/features/email-thread/queries/discarded-drafts.test.ts"
  - "apps/web/src/features/email-thread/queries/offline-reply.test.ts"
  - "apps/web/src/features/email-thread/queries/thread-source.ts"
  - "apps/web/src/features/email-thread/views/message-container.tsx"
  - "apps/web/src/features/email-thread/views/thread-reply-input.tsx"
  - "apps/web/src/features/next-soup/actions/make-discard-draft-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-discard-draft-action.ts"
  - "apps/web/src/lib/queries/email/draft-queue.test.ts"
  - "apps/web/src/lib/queries/email/draft-queue.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.ts"
  - "apps/web/src/lib/queries/email/local-drafts.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-world.ts"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-10-pr731-keep-a-discard-from-silently-losing-another-tab-s-text.md"
severity: user-facing
source: written
---

# fix(email-compose): keep a discard from silently losing another tab's text

[#731](https://github.com/macro-inc/macro-internal/pull/731).

## Symptom

With a reply draft open in two tabs, discarding it in one tab while the other was typing either kept the draft on the server with no word to anyone, deleted text the discarding tab had never shown, or hid the text the other tab had kept as a new draft until a reload.

## Root cause

- **Withdrawn discards.** A store write withdrew a requested discard until the queue admitted it ("an edit drops a discard the queue has not admitted", #10253). The other tab's edit dropped the request; its next save then replaced the queued delete, which shares the save's coalescing key (#10360).
- **Discards past what was shown.** `deleteEmailDraftQueued` re-read the working copy at enqueue time, so it deleted whatever revision the copy held then.
- **Over-broad hiding.** The thread's `deleteDraftForMessage` hid whichever draft answered the message when the delete resolved, which could be the other tab's newly kept draft (#596).

## Fix

- A requested discard holds against every writer except the composer that asked. Each composer has an id, passed as `writer` on its local saves and recorded as `deleteRequestedBy` on its discards; list and card discards name their attempt. A refused writer keeps its text as a new draft through #607's path.
- A discard carries the working-copy version its view showed, and is refused, without queueing, if the copy moved past it ("This draft changed in another tab. Reopen it to discard the latest version."). A view joining another's discard takes that discard's revision.
- The thread hides the draft id it discarded, and nothing when the composer held none. The Drafts list reports a refused discard as failed.

## How it was found

A dev walk of the fix that keeps typed text when another tab discards (#607): one tab discarded while the other typed, and the draft survived on the server with both tabs silent.

## Prevention

Unit tests that fail without the change: the store refusing another composer's edit and still admitting the discard; a list discard holding against every writer; a stale discard refused; a joined discard keeping the requested revision; the queue queueing nothing for a moved copy; the card's version and exact forget; the composers' refusal alert; the Drafts list's failure; the thread still showing a kept draft after a late forget.

## Prior art

- #10253: introduced "an edit drops a discard the queue has not admitted", the rule that let another tab withdraw a discard.
- #10360: a late save could undo a discard through the shared coalescing key; same key, now reached through a withdrawn request.
- #607: keeps a writer's text as a new draft once a discard is admitted; this fix extends that refusal to requested discards.
- #596: the thread hides a discarded reply's card by message, which hid the other tab's kept draft.
- #563, #570, #582: thread cards for discards refused or done in another tab; same cross-tab discard surface.
- #11255, #11324: keep newer text when a draft was sent elsewhere or a send undone; same principle, never drop text the acting view did not show.
- #13453: finishes a discard the tab closed on; the replay path this change keeps joining the original request.
