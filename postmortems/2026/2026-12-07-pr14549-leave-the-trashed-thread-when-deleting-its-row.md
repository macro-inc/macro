---
pr: 14549
title: "fix(mail): leave the trashed thread when deleting its row"
date: 2026-12-07
area: "mail"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/primitives/create-email-open-thread.ts"
  - "apps/web/src/features/email-view/primitives/create-email-open-thread.test.ts"
  - "apps/web/src/features/next-soup/actions/entity-action-context.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.test.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: written
---

# fix(mail): leave the trashed thread when deleting its row

[#14549](https://github.com/macro-inc/macro/pull/14549), not yet merged.

## Symptom

Trashing the thread shown in the desktop reading pane from its row removed
that row and moved the list cursor, but the pane kept showing the trashed thread.

## Root cause

Optimistic removal changes the focused entity from the removed thread to
undefined before the action focuses its neighbour. The previous-cursor tracker
then overwrote the removed thread's identity with undefined, so the follow
callback could no longer tell that the action had left the shown thread.

## Fix

Give the Mail follow primitive the trashed identities and surviving row after
the action moves focus. It follows the survivor when the shown thread was
trashed, or closes the reader when none survives. Other shown threads stay
open. Undo restores row focus without reopening the thread, matching header
Delete. Revealing the restored row waits for row layout and scroll anchoring
to settle. Other list consumers retain their existing focus behavior.

## How it was found

A desktop browser check with the reading pane enabled reproduced the issue
on both a preview and the deployed development build.

## Prevention

Reactive-row regressions remove middle, last, and selected rows before advancing
the cursor, then verify the pane follows. Another case verifies deleting a
different row preserves the open thread. The affected regressions fail without
explicit Trash handling; the only-row and Undo cases also exercise the real
delete action and list controller.

## Prior art

- [#13050](https://github.com/macro-inc/macro/pull/13050): follow actions on the shown row while preserving another open thread.
- [#13193](https://github.com/macro-inc/macro/pull/13193): cover immediate and deferred removal when advancing past trashed rows.
- [#8228](https://github.com/macro-inc/macro/pull/8228): list focus may independently move when data removes its row.
- [#14274](https://github.com/macro-inc/macro/pull/14274): optimistic disappearance can invalidate cursor handoffs.
