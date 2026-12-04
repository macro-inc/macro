---
pr: 6751
title: "fix(loro-mirror): drop the doc listener before free"
date: 2026-09-22
area: "loro-mirror"
crates:
  - "loro-mirror"
paths:
  - "packages/loro-mirror/src/core/mirror.ts"
  - "packages/loro-mirror/tests/core/mirror-dispose.test.ts"
severity: user-facing
source: backfilled
---

# fix(loro-mirror): drop the doc listener before free

[#6751](https://github.com/macro-inc/macro/pull/6751), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Opening or leaving a document could throw an uncaught `null pointer passed to rust` from `loro_wasm_bg.js`. The stack frame is wasm-bindgen's throw helper (`__wbindgen_throw`); the failure is a `LoroDoc` method running after `free()` has already zeroed the JavaScript wrapper.

`LoroDoc.free()` drops the Rust doc, and `Drop` commits any open transaction and flushes subscribers. The mirror subscribed with `doc.subscribe` and never unsubscribed. `dispose()` only removed per-container listeners, then `LoroManager.dispose()` and `reset()` called `doc.free()`. With an uncommitted edit still open (a selection update that calls `getOrCreateContainer`, or `setState` throwing before `commit`), that flush invokes `handleLoroEvent`, which calls `doc.toJSON()` on the zeroed wrapper. Loro catches the exception inside `callPendingEvents` and rethrows it on a microtask, so it shows up as an uncaught error rather than at the `free()` call site.

`Mirror.dispose()` now marks the mirror disposed, drops the root doc subscription, and ignores a callback that was already queued. `LoroManager` already disposes the mirror before freeing the doc, on both unmount and sync reset.

## How it was found

_not recorded_

## Prevention

- [x] `bunx vitest run tests/core/mirror-dispose.test.ts` in `packages/loro-mirror` (leaves an uncommitted edit, disposes, frees, expects no unhandled rejection)
- [x] The same test fails with `null pointer passed to rust` if the unsubscribe is removed
- [ ] Open a document, type, then navigate away, and confirm the console stays clear of `null pointer passed to rust`
- [ ] Trigger a sync reset on a document with a pending local edit and confirm the same

## Prior art

_not recorded_
