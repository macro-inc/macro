---
pr: 14700
title: "fix(macro-rpc): enforce deadlines and drain reflection"
date: 2026-12-08
area: "macro-rpc"
crates:
  - "macro_rpc"
paths:
  - "Cargo.lock"
  - "crates/platform/http/macro_rpc/AGENTS.md"
  - "crates/platform/http/macro_rpc/Cargo.toml"
  - "crates/platform/http/macro_rpc/src/client.rs"
  - "crates/platform/http/macro_rpc/src/client/test.rs"
  - "crates/platform/http/macro_rpc/src/deadline.rs"
  - "crates/platform/http/macro_rpc/src/deadline/test.rs"
  - "crates/platform/http/macro_rpc/src/server.rs"
  - "crates/platform/http/macro_rpc/src/server/test.rs"
  - "docs/development/rpc.md"
severity: user-facing
source: written
---

# fix(macro-rpc): enforce deadlines and drain reflection

[#14700](https://github.com/macro-inc/macro/pull/14700), opened 2026-12-08.

## Symptom

Expired calls could reach a handler. An idle or backpressured reflection
stream could keep shutdown waiting after the server stopped accepting connections.

## Root cause

The client measured its remaining retry budget before cloning the message.
The server dispatched before rejecting a zero budget. Reflection read input
in a separate task that outlived its response body. HTTP/2 send backpressure
can also keep Hyper from polling the response body during drain. Stream
deadlines were measured or enforced only when application code read them.

## Fix

Recheck the retry budget after cloning and reject zero timeouts before
calling the server handler. Measure caller deadlines from arrival and drop
streams at expiry. Close reflection request bodies and send an unavailable
status on the response when the server drains. Drop connections that are
still open after the drain grace.

## How it was found

Review of request dispatch and shutdown behavior in #14503.

## Prevention

Regression tests cover clone-time expiry, zero-budget dispatch, oversized
stream deadlines, unread streams, and reflection clients that keep the
request open or grant no HTTP/2 capacity for responses.

## Prior art

[#14481](https://github.com/macro-inc/macro/pull/14481) established the drain
signal used to terminate health watches during shutdown.
