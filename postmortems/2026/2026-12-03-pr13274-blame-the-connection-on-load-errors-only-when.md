---
pr: 13274
title: "fix(desktop): blame the connection on load errors only when offline"
date: 2026-12-03
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/EntityLoadGate.test.tsx"
  - "apps/web/src/lib/core/component/EntityLoadGate.tsx"
  - "apps/web/src/lib/i18n/locales/en/common.ts"
  - "apps/web/tests/email-e2e/states-thread-load.spec.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): blame the connection on load errors only when offline

[#13274](https://github.com/macro-inc/macro/pull/13274), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-65: Search view load error tells the user to check their internet connection when the server returned an HTTP error

## Fix

`LoadErrorPanel` always told the user to check their internet connection, even when the device was online and the server returned an error. It now says that only when the app is offline (native network status or TanStack's `onlineManager`) and otherwise shows a generic "Something went wrong while loading" message, with the panel's text moved to i18n keys.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-65/evidence/after-unit-test.log`: all 67 tests in the `EntityLoadGate`, `DocumentBlockContainer` and i18n suites pass. Online failures show the generic message, and native-offline and browser-offline failures still ask the user to check the connection.
- **Checks:** `just check`, `bun run check`, `bun run test` for the `EntityLoadGate`, `DocumentBlockContainer`, i18n, `EmailThreadLoadGate`, `EmailDetailView`, next-soup, agents-view and block-agent suites. Two failures, in `session-notifications.test.ts` (unbuilt agent_fold wasm) and `soup-view-input.test.ts` (request hash), also fail with main's code. The email e2e spec `states-thread-load.spec.ts`, which asserted the old text for a 500, is updated. It passes in the email browser e2e run on this branch. That run's other failures are in compose, drafts, Done/Undo and calendar specs, which don't touch the load panel.

## Prior art

_not recorded_
