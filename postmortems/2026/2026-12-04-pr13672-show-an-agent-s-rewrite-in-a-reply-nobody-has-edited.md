---
pr: 13672
title: "fix(email): show an agent's rewrite in a reply nobody has edited"
date: 2026-12-04
area: "email"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/email-compose/browser-test/thread-draft-refresh-fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/thread-draft-refresh.app.e2e.ts"
  - "apps/web/src/features/email-compose/browser-test/thread-draft-refresh.html"
  - "apps/web/src/features/email-thread/context/email-thread-context.ts"
  - "apps/web/src/features/email-thread/context/email-thread-view-context.tsx"
  - "apps/web/src/features/email-thread/email-thread.tsx"
  - "apps/web/src/features/email-thread/primitives/draft-refresh.test.ts"
  - "apps/web/src/features/email-thread/primitives/draft-refresh.ts"
  - "apps/web/src/features/email-thread/thread-presence-adapter.ts"
  - "apps/web/src/features/email-thread/views/thread-reply-input.test.tsx"
  - "apps/web/src/features/email-thread/views/thread-reply-input.tsx"
  - "apps/web/src/features/suggestions/AGENTS.md"
  - "apps/web/src/features/suggestions/draft-origin.tsx"
  - "apps/web/src/lib/core/agent-session/session-turn.test.ts"
  - "apps/web/src/lib/core/agent-session/session-turn.ts"
  - "docs/agent-guide/home.md"
  - "docs/architecture/email.md"
  - "postmortems/2026/2026-12-04-pr13672-show-an-agent-s-rewrite-in-a-reply-nobody-has-edited.md"
severity: user-facing
source: written
---

# fix(email): show an agent's rewrite in a reply nobody has edited

[#13672](https://github.com/macro-inc/macro/pull/13672), merged 2026-12-04.

## Symptom

Rewrite on a reply draft Macro wrote opened an agent that reported rewriting
the draft in place, but the reply in the open thread kept the old text, and
the draft later held the old text again.

## Root cause

A draft save pushes nothing to open threads. The thread's reply box was
mounted before the agent wrote, stayed mounted beside the agent split, and
never read the thread again, so it kept the version it opened with. The
person's next edit then saved that old text over the rewrite; the server
fences only sends, not edits, against an older version.

## Fix

A mounted reply box nobody has edited reads its thread again when the person
comes back to it (tab shown or split activated, once per return with a 10 s
cooldown) and when the agent session sent from its Rewrite finishes a turn
(`primitives/draft-refresh.ts`). A newer version remounts the box through its
existing seed key. An edited box, and a working copy whose save is unsent or
in flight, keep their text. Server-side fencing of stale edits is left for a
separate change.

## How it was found

The draft's metadata showed the agent's write confirmed by its read-back, then
two composer-shaped saves from the person's tab minutes later. The session's
navigation events showed the thread split stayed mounted throughout, and a
browser harness on the real composer showed no save without an edit.

## Prevention

`thread-draft-refresh.app.e2e.ts` mounts the real thread reply and editor: a
reopened thread, a return, and a finished Rewrite session each show the
rewrite and send no save, and an edited reply keeps its text; the return and
Rewrite cases fail without the fix. `draft-refresh.test.ts` and
`thread-reply-input.test.tsx` cover the cooldown, the session follow, and a
dirty, queued or unconfirmed working copy surviving a newer server draft.

## Prior art

- [#11147](https://github.com/macro-inc/macro/pull/11147): added the drafted-reply footer with Rewrite.
- [#13433](https://github.com/macro-inc/macro/pull/13433): limited suggestion drafts to the person's own inboxes and linked them to For you.
- [#11418](https://github.com/macro-inc/macro/pull/11418): settled a draft deleted elsewhere in an open composer.
- [#11271](https://github.com/macro-inc/macro/pull/11271): kept one unsent channel draft across two open tabs.

Pattern: an open composer holds a copy of shared draft state, and a change made
elsewhere (another tab, device or agent) never reaches it.
