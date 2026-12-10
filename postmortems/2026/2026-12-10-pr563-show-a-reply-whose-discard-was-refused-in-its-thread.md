---
pr: 563
title: "fix(email-thread): show a reply whose discard was refused in its thread"
date: 2026-12-10
area: "email-thread"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/context/email-thread-context.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.ts"
  - "apps/web/src/features/email-thread/primitives/thread-drafts.ts"
  - "apps/web/src/features/email-thread/queries/offline-reply.test.ts"
  - "apps/web/src/features/email-thread/queries/thread-source.ts"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-10-pr563-show-a-reply-whose-discard-was-refused-in-its-thread.md"
severity: user-facing
source: written
---

# fix(email-thread): show a reply whose discard was refused in its thread

[#563](https://github.com/macro-inc/macro-internal/pull/563).

## Symptom

After the server refused a reply's discard, Drafts showed the copy again with Retry discard, but the thread view it was discarded from did not. Pressing Reply there opened an empty composer, with no text, no banner and no server draft, until the thread was reopened. On a phone the draft card stayed away the same way.

## Root cause

The thread view remembers discarded drafts by the message they answer, so a lagging server read can't bring one back. Nothing ever released that memory except an undo restoration. A refused discard puts the working copy back in the thread source as `delete-failed`, but the memory hid every draft for that message, the returned copy included. This predates [#525](https://github.com/macro-inc/macro-internal/pull/525): it happened whether or not the copy knew its server draft.

## Fix

- `thread-source.ts` names the drafts whose discard was refused and not yet requested again.
- `thread-drafts.ts` numbers each discard and derives its state. A discard is released when its draft is refused after the discard, and stays released through Keep editing until the next discard.
- A draft discarded again while the view still lists it as refused, as Retry discard and the touch card do before the view's copies refresh, waits until it leaves that list. Only a later refusal counts.

## How it was found

On the dev walk of #525: a reply's discard refused on every attempt, then Reply in the same view opened an empty composer, while the thread opened fresh from Drafts offered the copy. The new test failed on main for both kinds of copy. An independent review of the first version found that it released any discard whose draft was listed as refused at that moment. Retry discard and the touch card discard before the view's copies refresh, so their discard was released at once and the deleted draft stayed offered.

## Prevention

`offline-reply.test.ts` runs the real thread source and thread state through each case, for a copy that knew its server draft and one that never learned it:

- discard, refusal, Keep editing and a second discard;
- Retry discard in the composer's order from a refused copy, a second refusal, and a Retry discard that commits.

They fail on main, and the Retry discard cases fail on the first version.

Prior art:

- [#509](https://github.com/macro-inc/macro-internal/pull/509) and [#518](https://github.com/macro-inc/macro-internal/pull/518) hid discarded drafts across lagging reads and dropped a discarded copy's Drafts row at once.
- [#525](https://github.com/macro-inc/macro-internal/pull/525) made a copy that never learned its server ID own its message.
- None released a discard the server refused.
