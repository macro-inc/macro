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
source: enriched
---

# fix(webhook): open every event stream with a comment so its headers leave at once

[#12905](https://github.com/macro-inc/macro/pull/12905), merged 2026-12-01.

## Symptom

Quiet webhook event streams could time out before macrod received headers, so agent triggers did not reach it.

## Root cause

The gateway held headers until the first SSE body bytes. A quiet stream could wait for a heartbeat or its first keepalive longer than the client's ten-second startup deadline.

## Fix

`webhook/src/inbound/stream_router.rs` emits an initial SSE comment as soon as the connection opens. This gives the gateway body bytes to flush with the headers.

## How it was found

Production opens measured 6–18.6 seconds to headers, and traces showed 66 client abandonments around the deadline.

## Prevention

`crates/webhook/src/inbound/stream_router/test.rs` covers the immediate initial stream content.

## Prior art

None found.
