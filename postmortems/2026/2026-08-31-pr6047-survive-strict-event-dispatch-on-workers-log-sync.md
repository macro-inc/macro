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
source: enriched
---

# fix(collaboration): survive strict-Event dispatch on Workers; log sync frame decode failures

[#6047](https://github.com/macro-inc/macro/pull/6047), merged 2026-08-31.

## Symptom

MCP and in-app AI document edits failed with a ten-second initial-sync timeout.

## Root cause

`websocket.ts` copied browser event metadata into a new `MessageEvent`. A stricter worker runtime could throw during that copy and interrupt message dispatch.

## Fix

The wrapper falls back to a data-only event when event metadata cannot be copied. Deserialization failures log the frame shape and a URL stripped of its query.

## How it was found

Instrumented development requests showed the server sent the initial sync and an independent probe decoded the received frame.

## Prevention

No new regression test added.

## Prior art

None found.
