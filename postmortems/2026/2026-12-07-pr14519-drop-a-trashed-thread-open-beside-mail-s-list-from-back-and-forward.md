---
pr: 14519
title: "fix(mail): drop a trashed thread open beside Mail's list from Back and Forward"
date: 2026-12-07
area: "mail"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/features/block-email/component/useEmailThreadTools.tsx"
  - "apps/web/src/features/next-soup/actions/make-delete-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/src/features/next-soup/email-trash-history.ts"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-04-pr13824-let-the-browser-s-back-reach-a-thread-whose-trash-was-undone.md"
  - "postmortems/2026/2026-12-07-pr14519-drop-a-trashed-thread-open-beside-mail-s-list-from-back-and-forward.md"
severity: user-facing
source: written
---

# fix(mail): drop a trashed thread open beside Mail's list from Back and Forward

[#14519](https://github.com/macro-inc/macro/pull/14519), not yet merged.

## Symptom

On desktop, after trashing the open email thread from its title menu
(Delete), Back went to the trashed thread again instead of the list it was
opened from.

## Root cause

On desktop a thread opens inside Mail's own view: its entry is
`/app/mail/<threadId>`, and its split content is Mail's view
(`{type: 'component', id: 'mail'}`), with the thread only in the route params.
Trash's history removal matched `content.id` against the thread ids, which
only matches a thread open as its own item (`/app/email/<id>`, touch). The
thread header's Delete (and #) never called the removal at all, on any
device.

## Fix

One helper, `removeTrashedEmailsFromHistory`, drops entries that show a
trashed thread either way: content whose id is the thread, or whose route
leaf is `mail-thread` with that `threadId`. List Trash and the thread
header's Trash both use it. Removal waits for navigation to settle and
waits for the delayed list cursor-follow before pruning older thread entries.
The follow wait is cancelled by Undo/session changes and bounded when the list
cannot move, so its reactive subscription cannot linger. Both paths release it on Undo or a failed Trash, as #13824 does for lists.

## How it was found

A dev walk of an earlier Back-after-Trash fix. Reproduced on dev at 1440 px:
Sent list, open a thread beside it, Delete from its title menu, then Back
landed on the trashed thread.

## Prevention

A delete action test feeds the removal a desktop entry (Mail's view with a
`mail-thread` leaf) and fails without the route match. Additional regressions
cover pending navigation, the thread still shown beside the list, and Undo
that finishes before deferred removal.

## Prior art

- #13759: a deleted project is matched by route leaf and params on every
  route form it opens as; the id is captured before any await.
- #13824: Undo and a failed Trash release the removal.
- #13781: removed entry ids are forgotten so the browser's Back passes over
  them.
- #322: introduced `globalRemoveFromSplitHistory` for deletions.
- #13775: a page's own delete and a list's delete must behave alike.
