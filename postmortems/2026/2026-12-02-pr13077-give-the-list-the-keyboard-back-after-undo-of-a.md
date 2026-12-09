---
pr: 13077
title: "fix(email): give the list the keyboard back after Undo of a Trash"
date: 2026-12-02
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/actions/make-delete-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/tests/email-e2e/organise-state.spec.ts"
severity: user-facing
source: enriched
---

# fix(email): give the list the keyboard back after Undo of a Trash

[#13077](https://github.com/macro-inc/macro/pull/13077), merged 2026-12-02.

## Symptom

Using Undo on Mail's Moved to Trash notice could leave focus on the page, so list navigation shortcuts stopped responding.

## Root cause

The toast action took focus as it closed, and the restore operation did not refocus the list or the row the user had been on.

## Fix

Use `keepFocus` on the Undo action and refocus the list in `make-delete-action.ts`. Restore the previous row when it returns if focus and selection have not moved on.

## How it was found

_not recorded_

## Prevention

Add undo focus coverage in `features/next-soup/actions/make-delete-action.test.ts`.

## Prior art

- [#13026](https://github.com/macro-inc/macro/pull/13026): Earlier change to return the trashed email immediately on Undo.
