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
severity: user-facing
source: written
---

# fix(macro-rpc): enforce deadlines and drain reflection

[#14700](https://github.com/macro-inc/macro/pull/14700), opened 2026-12-08.

## Symptom

Expired calls could reach a handler. An idle reflection stream could keep
graceful shutdown waiting after the server stopped accepting connections.

## Root cause

The client measured its remaining retry budget before cloning the message.
The server dispatched before rejecting a zero budget. Reflection read input
in a separate task that outlived its response body. Stream deadlines were
measured or enforced only when application code read them.

## Fix

Recheck the retry budget after cloning and reject zero timeouts before
calling the server handler. Measure caller deadlines from arrival and drop
streams at expiry. Close reflection request bodies and send an unavailable
status on the response when the server drains.

## How it was found

Review of request dispatch and shutdown behavior in #14503.

## Prevention

Regression tests cover clone-time expiry, zero-budget dispatch, unread
streams, and draining reflection while a client keeps its request open.

## Prior art

[#14481](https://github.com/macro-inc/macro/pull/14481) established the drain
signal used to terminate health watches during shutdown.
