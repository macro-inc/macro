---
pr: 570
title: "fix(email-thread): drop a reply's draft card when another tab deletes it"
date: 2026-12-10
area: "email-thread"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/context/email-thread-context.ts"
  - "apps/web/src/features/email-thread/queries/discarded-drafts.test.ts"
  - "apps/web/src/features/email-thread/queries/thread-source.ts"
  - "apps/web/src/features/email-thread/views/message-container.tsx"
  - "apps/web/tests/email-e2e/ways-thread-phone.spec.ts"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-10-pr570-drop-a-replys-draft-card-when-another-tab-deletes-it.md"
severity: user-facing
source: written
---

# fix(email-thread): drop a reply's draft card when another tab deletes it

[#570](https://github.com/macro-inc/macro-internal/pull/570).

## Symptom

On a phone or tablet with the same thread open in two tabs, deleting a reply in one tab left its **Draft** card in the other until reload. The draft could be deleted from its card, its composer or the Drafts list. Tapping the stale card opened the deleted text. A desktop tab cleared within seconds.

## Root cause

The thread keeps a draft that a later read drops, so that an open composer never collapses. Removal is left to whoever deletes the draft. Desktop's inline composer follows its own draft through the lifecycle bus and closes. A touch card has no composer mounted, and nothing told it that another tab had deleted its draft. The thread source in that tab did know, because the local draft store broadcasts its writes, but the card never asked it.

## Fix

The thread source names the drafts this device discarded or is discarding, by every id they have:

- a copy's own pending or finished discard, which a refused discard releases;
- deletions heard on the lifecycle bus for drafts no copy here follows.

The touch card hides when its own draft's id is in that set. Nothing is hidden by message, so a newer reply to the same message still shows. The composer and desktop are unchanged.

## How it was found

Reproduced on dev with touch emulation in two tabs. The card stayed at once, after 10 s and after 30 s, while the database had no draft. Two desktop tabs cleared within 10 s.

An independent review of the first version found a problem with how it worked. On any heard deletion, it made the thread forget every draft for that message. That hid a reply retyped after clearing the composer, and newer replies written in the other tab. It also missed Drafts-list deletes, which name the copy by its handle rather than its server id.

## Prevention

`ways-thread-phone.spec.ts` deletes a reply in one phone tab and expects the other tab's card to go within 5 s. The other tab's websockets are blocked so it hears only this device. A browser run of that test on main, without the fix, failed at that assertion. `discarded-drafts.test.ts` covers three cases: a heard deletion, both ids of a copy while it is discarded, and the release on a refused discard.

Prior art:

- [#509](https://github.com/macro-inc/macro-internal/pull/509) taught the thread source to hide drafts behind a pending discard, across lagging reads.
- [#518](https://github.com/macro-inc/macro-internal/pull/518) dropped a discarded copy's Drafts row at once.
- [#563](https://github.com/macro-inc/macro-internal/pull/563) releases a refused discard in the view it was made in.

All three kept per-view memory keyed by message. This fix keys by draft id.
