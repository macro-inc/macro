---
pr: 622
title: "fix(crm): show a list archive in progress until the server confirms it"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/ConfirmDialog.test.tsx"
  - "apps/web/src/components/ui/components/ConfirmDialog.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/crm-hide-action.tsx"
  - "apps/web/src/features/next-soup/actions/index.ts"
  - "apps/web/tests/functional/crm-list-archive.spec.ts"
  - "apps/web/tests/functional/crm-list-archive/fixture.tsx"
  - "apps/web/tests/functional/crm-list-archive/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr622-show-a-list-archive-in-progress-until-the-server-confirms-it.md"
severity: user-facing
source: written
---

# fix(crm): show a list archive in progress until the server confirms it

[#622](https://github.com/macro-inc/macro-internal/pull/622).

## Symptom

Choosing Archive or Restore from a company row's menu on Companies closed the confirmation at once, and nothing showed the change was saving until the list refetched, several seconds later on dev. A refused write showed only a toast.

## Root cause

The row action awaited the shared imperative `confirmDialog`, which resolves and closes on the confirm press, and only then started the write. `confirmDialog` had no way to keep the dialog open while a caller's action ran, so the record page, which renders its own `ConfirmDialog` with `pending`, got the in-progress state in #613 and the list did not.

## Fix

`confirmDialog` takes an optional `save`: the dialog stays open and pending while it runs, closes when it resolves true, and stays open to try again or cancel otherwise, with focus back on the pressed button. The list action uses it with the record page's copy and inline error, and gives the list the keyboard back on cancel as delete does.

## How it was found

Found while fixing the record page's archive in #613.

## Prevention

A `ConfirmDialog` unit test holds a save and checks the dialog stays pending, survives Escape and a refusal, and closes on success (it fails on the old `confirmDialog`). A functional spec runs the real list action on phone and desktop with a held write, including focus after a refusal and after cancel.

## Prior art

- #613 (fix(crm): send an archive at once and keep it alive through a reload): the record page's pending confirmation and spinner, the precedent here.
- #13703 (fix(crm): keep focus on the record after Archive or Restore): a disabled pending control drops focus; restore it after the outcome.
- #13958 (fix(crm): resume email sync when restoring a company): the last change to this action and the shared restore mutation, whose payload this keeps.
- #13575 (fix(toasts): drop success toasts the UI already confirms): no success toast where the screen already shows the result.
