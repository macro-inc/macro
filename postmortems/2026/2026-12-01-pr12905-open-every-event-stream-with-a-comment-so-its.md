---
pr: 12905
title: "fix(webhook): open every event stream with a comment so its headers leave at once"
date: 2026-12-01
area: "webhook"
crates:
  - "webhook"
paths:
  - "crates/webhook/Cargo.toml"
  - "crates/webhook/README.md"
  - "crates/webhook/src/inbound/stream_router.rs"
  - "crates/webhook/src/inbound/stream_router/test.rs"
severity: user-facing
source: backfilled
---

# fix(webhook): open every event stream with a comment so its headers leave at once

[#12905](https://github.com/macro-inc/macro/pull/12905), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

macrod opens `GET /dss/webhook/events/stream` to hear agent triggers (@mentions, DMs). On a quiet stream, the response headers don't reach the client until the stream's first body bytes, which are the next heartbeat or the first `: keep-alive` comment 20 s after open. Since v2026.11.23.0, macrod gives the headers 10 s. When heartbeats are paused (the server logs "webhook stream consumer stopped progressing; heartbeats paused" many times a day), every connect fails with `StreamStartTimeout`. While the stream is down, mentions never become sessions.

Measured on prod (read-only opens, aborted after the headers):
- Time to headers was 6.0–18.6 s.
- Four parallel opens on different tasks all received their headers in the same millisecond, the shared heartbeat tick.
- Indexed spans for Nov 26 – Dec 1 show 66 opens abandoned by the client at about 10 s, across about 40 customers. The handler answers in 2–9 ms.

## Fix

- `crates/webhook/src/inbound/stream_router.rs`: every stream starts with one SSE comment, `: open`, written immediately, so the headers and the first body bytes leave together. Over a direct socket the service already sends the headers at once (the new test, run without the fix, receives them and then waits), so it is the gateway that holds them back until the first body bytes. SSE clients ignore comments: macrod's `eventsource-stream`, the SDK listener and browser `EventSource` all do. Comments move no cursor and don't count as heartbeats.
- Regression test over a real socket: a stream with no events and no heartbeats delivers its headers and the opening comment within 1 s.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
