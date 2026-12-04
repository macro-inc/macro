---
pr: 8205
title: "fix(hotkeys): ignore keyless key events and scope duplicate-token warning"
date: 2026-10-18
area: "hotkeys"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/hotkey/hotkeys.test.ts"
  - "apps/web/src/lib/core/hotkey/hotkeys.ts"
severity: user-facing
source: backfilled
---

# fix(hotkeys): ignore keyless key events and scope duplicate-token warning

[#8205](https://github.com/macro-inc/macro/pull/8205), merged 2026-10-18.

## Symptom

_not recorded_

## Root cause

Two hotkey registry errors show up in production telemetry:

- `Cannot read properties of undefined (reading 'toLowerCase')`: 86 web-app logs in the last 7 days, about 20 users, on `/app/onboarding`, `/app/login`, `/app/book/*` and settings pages. Chrome autofill dispatches trusted `keydown`/`keyup` events that have no `key`. The capture-phase listeners in `useHotKeyRoot` pass them to `normalizeEventKeyPress`, which calls `key.toLowerCase()` unguarded.
- `Hotkey token "…" is already registered with a different command`: thousands of warnings a week on web and desktop, mostly `entity.step.*`, `email.trash`, `entity.jump.end` and `unifiedList.navigation.parent`. This isn't a remount leak, since owner-bound disposal already cleans up registrations. The check compared the new command against the first same-token command anywhere in the global token map, but tokens are shared across scopes by design. For example, `entity.step.end` is `['arrowdown', 'j']` in `useListInteractions`, `['j']` in soup and `['j', 'arrowright']` in entity detail, and `getActiveCommandByToken` resolves the token by active branch. So every time a list and a detail view, or two list kinds, were mounted together, or one replaced the other before cleanup ran, it logged a false warning.

## Fix

- `useHotKeyRoot` (`hotkeys.ts`): `shouldIgnoreKeyEvent` now drops events whose `key` is not a string, alongside synthetic events. I rejected normalizing to `''` because a keyless event would then still run `checkHotKeys` and could re-fire a hotkey whose key is still in `pressedKeys`.
- `registerHotkey` (`hotkeys.ts`): the duplicate check only considers same-token commands in the target scope, the same scope the existing override-replacement uses. A same-token, same-scope registration with different keys still warns. Re-registering identical keys in a scope stays idempotent through the existing replacement.
- `hotkeys.test.ts` adds regression guards:
  - Keyless `keydown`/`keyup` events neither throw nor re-run a held hotkey.
  - Remounting a registration in the same scope, including a new instance registering before the old one cleans up, leaves one registration and no warning.
  - The same token in another scope does not warn.
  - The same token with other keys in the same scope does warn.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/hotkey/hotkeys.test.ts`

## Prior art

_not recorded_
