---
pr: 624
title: "fix(email): show edits saved in another tab in an open reply"
date: 2026-12-10
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/components/email-date-selector.tsx"
  - "apps/web/src/features/email-compose/primitives/draft-identity.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/tests/reply.ts"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/email-thread/views/thread-reply-input.test.tsx"
  - "apps/web/src/features/email-thread/views/thread-reply-input.tsx"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-10-pr624-show-edits-saved-in-another-tab-in-an-open-reply.md"
severity: user-facing
source: written
---

# fix(email): show edits saved in another tab in an open reply

[#624](https://github.com/macro-inc/macro-internal/pull/624).

## Symptom

The same reply was open inline in two desktop tabs, and both had been typed in. An edit saved in one tab stayed out of the other until that tab was reloaded, even after the other tab lost focus. The stale tab never overwrote the save: its next edit was refused instead. On a phone, the closed Draft card showed the edit in both tabs.

## Root cause

The inline reply mounts from a seed key made of the draft's id and update time. Until the box is first used, a newer draft remounts it. The first edit latches the key, so that later thread reads, mostly echoes of the box's own saves, never remount the box under the person typing. Nothing could tell another tab's save from such an echo, so the latch never lifted for the rest of the box's life. The phone card has no composer mounted, so it simply follows the thread. The latch predates the recent cross-tab draft fixes, which left it as it was.

## Fix

The draft identity observer already rereads the working copy on every store change. It now hands each read to the reply composer. A copy of the same generation at a revision past the one the box last read or wrote can only come from another writer.

The composer reports that copy once the box holds nothing the copy lacks:
- every edit here is written;
- no send, schedule, restore, inbox move or rewrite is under way;
- no state lives outside the copy: Rewrite's instruction, the send-time menu, a picked send time, a dismissed signature, a recipient still being typed, or a file uploading or being removed.

It checks again as those clear. The thread lifts the latch once its draft shows that copy, because the form seeds recipients and subject from the thread's draft. The box then remounts through the path it uses before its first edit. Any use of the box first drops the report.

## How it was found

A dev check of #596 in two desktop tabs, on 2026-12-10.

An independent review of the first version found several gaps:
- a remount could drop a picked send time, a dismissed signature or an upload in flight;
- a copy seen while Rewrite was open was never taken afterwards;
- the box could remount on its own last write with the body of one copy and the recipients of another.

A second review found that an open send-time menu, with nothing picked yet, was not held. The fix covers all of these.

## Prevention

- `draft-session-scenarios.test.ts`:
  - the reply composer reports another tab's save once its own edits are written;
  - it catches up once Rewrite or the send-time menu closes;
  - two boxes on one copy remount without writing for each other;
  - it holds for unwritten or refused text, a picked send time and a dismissed signature.
- `thread-reply-input.test.tsx`: the thread remounts the box in either order of report and thread update, and keeps a box used again in between.
- Five of these fail without the change.

Prior art:

- [#13672](https://github.com/macro-inc/macro/pull/13672) added the return-to-thread refresh for a reply nobody has edited, and deliberately left edited boxes alone. This fix covers edited boxes that hold nothing unsaved.
- [#10015](https://github.com/macro-inc/macro/pull/10015) showed an agent's newer revision in an open card only with no pending local edits or writes, by remounting it. This fix uses the same rule.
- [#582](https://github.com/macro-inc/macro-internal/pull/582) and [#570](https://github.com/macro-inc/macro-internal/pull/570) kept an open composer on its own draft's lifecycle, so nothing remounts under the person typing. The holds keep that promise.
- [#13335](https://github.com/macro-inc/macro/pull/13335): the card key must not change while a reply settles. The remount changes only the seed key, never the card key.
