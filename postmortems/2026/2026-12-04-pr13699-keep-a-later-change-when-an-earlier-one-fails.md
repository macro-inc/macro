---
pr: 13699
title: "fix(calendar): keep a later change when an earlier one fails"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/tests/cache-notices.test.tsx"
severity: user-facing
source: written
---

# fix(calendar): keep a later change when an earlier one fails

[#13699](https://github.com/macro-inc/macro/pull/13699).

## Symptom

When an event edit, invite or delete failed while another calendar change was out or had just finished, that other change showed its old state until the next reread: a deleted event came back for a moment, an answer to an invite reverted, or an edit looked undone.

## Root cause

A failed edit, invite or delete rolls back by putting back a snapshot of every week it patched, taken when it started (`snapshotOccurrenceViewports`). Changes made after that snapshot were not in it, and the restore did not re-apply their held patches. A change that had already finished had often lost its held patch too, since released patches were pruned once no read from before their release was out.

## Fix

The restore re-applies, in order, the held patches of changes made after its snapshot. A released patch is kept while any older change is still out, because that change's failure puts back a week from before it. Reads still apply a released patch only to answers for reads that started before its release.

## How it was found

Code review while fixing answers to invites blinking back (#13684).

## Prevention

`cache-notices.test.tsx` fails an edit while a later delete is out, after a later delete has finished, and while a later answer to an invite is out. It records every week shown and checks the later change never shows its old state. Each test fails without the re-applied patches; the finished-delete test also fails without keeping released patches while an older change is out.

## Prior art

- [#13573](https://github.com/macro-inc/macro/pull/13573) `postmortems/2026/2026-12-04-pr13573-keep-a-deleted-event-off-the-week-while-the-delete-is-out.md`: held patches over viewport reads, which this extends to rollback restores.
- [#13684](https://github.com/macro-inc/macro/pull/13684) `postmortems/2026/2026-12-04-pr13684-keep-a-new-answer-to-an-invite-from-blinking-back-to-the-old-one.md`: answers to invites hold their patch too, so a restore now keeps them.
