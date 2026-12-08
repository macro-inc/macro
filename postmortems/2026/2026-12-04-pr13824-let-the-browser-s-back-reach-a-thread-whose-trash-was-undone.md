---
pr: 13824
title: "fix(mail): let the browser's Back reach a thread whose Trash was undone"
date: 2026-12-04
area: "mail"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/layoutUtils.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/src/lib/split-router/README.md"
  - "apps/web/src/lib/split-router/history/memory.ts"
  - "apps/web/src/lib/split-router/history/shared.ts"
  - "apps/web/src/lib/split-router/history/types.ts"
  - "apps/web/src/lib/split-router/router/create-router.ts"
  - "apps/web/src/lib/split-router/router/pane-navigation.ts"
  - "apps/web/src/lib/split-router/router/url.ts"
  - "apps/web/src/lib/split-router/tests/history.test.ts"
  - "apps/web/src/lib/split-router/tests/router.test.ts"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-04-pr13824-let-the-browser-s-back-reach-a-thread-whose-trash-was-undone.md"
severity: user-facing
source: written
---

# fix(mail): let the browser's Back reach a thread whose Trash was undone

[#13824](https://github.com/macro-inc/macro/pull/13824), merged 2026-12-07.

## Symptom

On a touch device, after trashing an email thread from a list and pressing
Undo, the browser's Back passed over entries showing the restored thread until
the tab reloaded.

## Root cause

Since #13781 a removal from split history forgets the entry ids it dropped
(kept per tab in `sessionStorage`) and keeps a rule for the rest of the
session that passes over host entries showing what it matched. Email Trash
removes the threads' entries the same way, but its Undo only restored the
threads: nothing ended the rule or stopped forgetting the ids, so Back kept
treating the restored thread as gone.

## Fix

The router can release one removal (`releaseRemoval`, by the predicate the
removal used): its rule ends and the history adapter stops forgetting its ids,
since `forget` now returns a stop function as `skip` does. A removal released
before its navigation commits forgets nothing. The split layout's
`globalRemoveFromSplitHistory` returns the release, and email Trash's Undo
calls it once the restore succeeds; a Trash whose write fails releases too,
since it puts the threads back. A released predicate stays released, so a
removal the runner deferred past the release forgets nothing. The panes' own
histories stay without the entries. A project delete can't be undone, so its
rule stays.

## How it was found

Raised in review of #13781. Reproduced on main's code against dev at phone
width with touch: open a thread from Mail's list, return to the list by a new
entry, trash the thread from its row and Undo; Back passed over the restored
thread. On desktop, and in Mail's list on tablets, a thread shows inside Mail's
own view, whose entries the Trash's predicate never matches, so the same steps
there removed nothing.

## Prevention

Split router tests cover a released removal's dropped entries, an entry no
pane holds that shows what it matched, a release before the removal's
navigation lands or before it runs, another removal staying in force, and
released ids staying released after a reload; the delete action's tests check
Undo releases only when the restore succeeds and a failed Trash releases. Each
fails without its part of the change.

## Prior art

- #13781: added the session-long pass-over rule and forgotten ids with no way
  to end them; this adds the release.
- #322: added `globalRemoveFromSplitHistory` for Trash, with no tie to Undo.
- #13237: carries Undo's side effects through `makeDeleteAction`; the release
  rides the same `restored` callback.
- #13234: an Undo releases only its own Trash's holds; the release is keyed by
  this Trash's predicate.
- #13682, #13702: Undo can arrive before the Trash's write or removal
  finishes; a release before the removal commits keeps it from forgetting.
