---
pr: 7205
title: "fix(editor): avoid duplicate document rebuilds on undo"
date: 2026-10-05
area: "editor"
crates:
  - "loro-mirror"
paths:
  - "docs/AGENT_GUIDE/documents.md"
  - "packages/loro-mirror/src/core/mirror.ts"
  - "packages/loro-mirror/tests/core/mirror-notifications.test.ts"
severity: user-facing
source: backfilled
---

# fix(editor): avoid duplicate document rebuilds on undo

[#7205](https://github.com/macro-inc/macro/pull/7205), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Bulk undo currently makes Loro Mirror rebuild the entire document and notify its subscribers for every changed nested container, even though its existing document subscription already handles the whole batch. Remove the redundant container subscriptions and their handler so each batch rebuilds and notifies once.

In a local mirror-only benchmark undoing edits to 1,000 text nodes, this changes 2,002 notifications to 1 and reduces elapsed time from 3.66 s to 42 ms. This measurement excludes Lexical rendering and network persistence; other large-document costs remain.

The production change is confined to `mirror.ts`. Includes a regression covering bulk edits, undo, redo, and remote imports (fails on main), plus browser verification notes.

Validation:
- All 72 Loro Mirror tests pass; package TypeScript check passes.
- Chromium: bulk edit, undo, and redo across 1,000 nodes each notify once and preserve exact document state.
- `nix develop --command just check` passes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/loro-mirror/tests/core/mirror-notifications.test.ts`

## Prior art

_not recorded_
