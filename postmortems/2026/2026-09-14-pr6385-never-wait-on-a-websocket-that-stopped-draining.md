---
pr: 6385
title: "fix(connection_gateway): never wait on a websocket that stopped draining"
date: 2026-09-14
area: "connection_gateway"
crates:
  - "connection_gateway"
  - "connection_gateway_client"
paths:
  - "crates/connection_gateway_client/src/client.rs"
  - "services/connection_gateway/src/service/connection.rs"
  - "services/connection_gateway/src/service/connection/test.rs"
  - "services/connection_gateway/src/service/sender.rs"
severity: user-facing
source: enriched
---

# fix(connection_gateway): never wait on a websocket that stopped draining

[#6385](https://github.com/macro-inc/macro/pull/6385), merged 2026-09-14.

## Symptom

A stalled browser websocket could block publishers for minutes and make an agent session fail while publishing a frame.

## Root cause

The outbound queue could fill, and `send_message` resumed an unbounded send after logging a slow-operation warning.

## Fix

In `connection_gateway/src/service/connection.rs`, delivery uses `try_send` and drops connections that cannot accept a message. The client adds a 15-second request timeout, and the bulk sender collects delivery outcomes without short-circuiting on the first error.

## How it was found

Production queue saturation and an end-to-end publish trace showed the wait reaching the agent frame deadline.

## Prevention

`connection_gateway/src/service/connection/test.rs` covers successful enqueue and dropping a saturated connection.

## Prior art

- [#5982](https://github.com/macro-inc/macro/pull/5982): Added timing diagnostics around the slow websocket operation.
