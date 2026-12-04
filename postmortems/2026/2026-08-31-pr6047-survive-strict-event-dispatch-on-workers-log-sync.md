---
pr: 6047
title: "fix(collaboration): survive strict-Event dispatch on Workers; log sync frame decode failures"
date: 2026-08-31
area: "collaboration"
crates:
  - "collaboration"
paths:
  - "packages/collaboration/src/websocket/core/websocket.ts"
severity: user-facing
source: backfilled
---

# fix(collaboration): survive strict-Event dispatch on Workers; log sync frame decode failures

[#6047](https://github.com/macro-inc/macro/pull/6047), merged 2026-08-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

One file: `packages/collaboration/src/websocket/core/websocket.ts`.

- **Fix**: construct the re-dispatched `MessageEvent` with a data-only fallback when copying `origin`/`lastEventId`/`source` throws. Consumers only read `data`.
- **Log**: when an incoming frame fails to deserialize, emit a clear error before rethrowing — frame shape (`ArrayBuffer of N bytes`), token-stripped socket path, and the exception. Previously that throw died inside the runtime's native dispatch with no trace, making an undecodable frame indistinguishable from a frame that never arrived.

The instrumentation and snapshot-fallback commits from earlier revisions of this branch are fully reverted; diagnostics served their purpose during the investigation.

## How it was found

_not recorded_

## Prevention

- Collaboration suite 228/228 (websocket transport tests included); ai-editing-worker suite 352/352; `tsc --noEmit` and biome clean in both packages.
- **Local e2e, healthy path**: `POST /edit` against the local stack → HTTP 200 in 7.3s. Behavior unchanged.
- **Local e2e, poisoned frame** (WS proxy XOR-corrupts the first server→client frame): still the expected 502 timeout, but the worker log now reads
  `websocket: failed to deserialize incoming message (ArrayBuffer of 3740 bytes) from ws://…/document/<id>/connect: BebopRuntimeError: Unrecognized discriminator while decoding FromRemote`
  — decode failures are no longer silent.

## Prior art

_not recorded_
