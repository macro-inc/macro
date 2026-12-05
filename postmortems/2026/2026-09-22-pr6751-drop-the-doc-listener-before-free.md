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
source: enriched
---

# fix(loro-mirror): drop the doc listener before free

[#6751](https://github.com/macro-inc/macro/pull/6751), merged 2026-09-22.

## Symptom

Opening or leaving a document could throw an uncaught “null pointer passed to rust” error.

## Root cause

In `packages/loro-mirror/src/core/mirror.ts`, `Mirror.dispose` left the root document subscription active. Freeing a document with a pending transaction flushed the callback, which called `toJSON` through the freed wrapper.

## Fix

Store and remove the root subscription during disposal, before the document is freed. Mark the mirror disposed so an already queued callback also exits.

## How it was found

The uncaught exception pointed to the generated Loro WASM throw helper.

## Prevention

Add `packages/loro-mirror/tests/core/mirror-dispose.test.ts` covering disposal and freeing with a pending transaction.

## Prior art

None found.
