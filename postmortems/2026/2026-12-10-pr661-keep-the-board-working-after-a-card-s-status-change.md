---
pr: 661
title: "fix(tasks): keep the board working after a card's status change"
date: 2026-12-10
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/core/Root.tsx"
  - "apps/web/src/features/tasks-view/AGENTS.md"
  - "apps/web/tests/functional/task-tree.spec.ts"
  - "apps/web/tests/functional/task-tree/fixture.tsx"
  - "postmortems/2026/2026-12-10-pr661-keep-the-board-working-after-a-card-s-status-change.md"
severity: user-facing
source: written
---

# fix(tasks): keep the board working after a card's status change

[#661](https://github.com/macro-inc/macro-internal/pull/661).

## Symptom

Changing a task's status from its card on the Tasks board threw "Stale read from <Show>". The card stayed in its old column, and the board stopped responding.

## Root cause

The card passes `canEdit={!readOnly() && ...}`, which Solid compiles to a getter that builds a memo on each read. `Property.Root` re-read that getter on every `ctx.canEdit()`, including from the edit trigger's click handler, which has no owner. Each click left a memo that nothing disposed. When the status write moved the card to another column, that memo re-ran outside the card's scope, before the card's `<Show>` was torn down, and read the task through the `<Show>` accessor that had already ended.

## Fix

`Property.Root` reads `canEdit` once, in a memo it owns, and gives that memo to the context. The caller's getter now runs only under the Root and is disposed with it. This covers every `Property.Root` caller that passes a conditional `canEdit`, including the side panel.

## How it was found

Reproduced in the task-tree functional fixture. Pausing on the exception showed the throwing memo had no owner and no observers.

## Prevention

The task-tree functional fixture has a Status board mode. Its new spec changes a card's status while the save is in flight and asserts the card moves without a page error. It fails on the code before this fix.

## Prior art

- [#12271](https://github.com/macro-inc/macro/pull/12271) postmortems/2026/2026-11-26-pr12271-stop-dropdown-items-creating-unowned-memos-on.md: a conditional JSX prop read from an event handler built an unowned memo; read such props through an owned or plain accessor.
- [#13063](https://github.com/macro-inc/macro/pull/13063) postmortems/2026/2026-12-02-pr13063-keep-phone-search-from-crashing-while-a-filter-is.md: a non-keyed accessor read during the update that ends it throws a stale read; read from the memo that drives the condition.
- Pattern: conditional props compiled to memos and read from event handlers leak unowned memos, which surface later as stale reads.
