---
pr: 2871
title: "fix(soup): restore focus on mark-done undo"
date: 2026-04-24
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/make-mark-done-action.ts"
  - "js/app/packages/entity/src/extractors-notification/mobile-notification-stacks.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-actions.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-stacks.tsx"
severity: user-facing
source: enriched
---

# fix(soup): restore focus on mark-done undo

[#2871](https://github.com/macro-inc/macro/pull/2871), merged 2026-04-24.

## Symptom

Undoing Mark Done could leave the original row without the keyboard focus or highlighted selection.

## Root cause

`make-mark-done-action.ts` did not capture the unified list's focused entity before the mutation. The notification-stack undo path also lacked the parent ID.

## Fix

Carry a focus-restoration callback into the Mark Done mutation and invoke it on undo alongside DOM focus restoration. Pass the row entity ID from desktop and mobile notification stacks and use it to restore list state and DOM focus.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
