---
pr: 1205
title: "fix(macrod): exit the service process after a fatal error instead of waiting for stdin to close"
date: 2026-12-12
area: "macrod"
crates:
  - "macrod_cli"
paths:
  - "crates/ai/macrod/cli/src/main.rs"
  - "crates/ai/macrod/cli/tests/service_exit.rs"
severity: user-facing
source: written
---

# fix(macrod): exit the service process after a fatal error instead of waiting for stdin to close

[#1205](https://github.com/macro-inc/macro-internal/pull/1205).

## Symptom

After a fatal error, `macrod service` kept running until its embedder closed
stdin. The desktop app restarts macrod only when its stdout closes, so it never
restarted it: the local runtime stayed in Error until stopped and started by
hand.

## Root cause

`service::run` waits on `tokio::io::stdin()` for shutdown. Tokio serves stdin
from a blocking-pool thread, and the runtime cannot finish dropping while that
read is pending, so `main` returning `ExitCode::FAILURE` did not end the
process.

## Fix

The `service` arm of `main` drops telemetry, flushes stdout and stderr, and
calls `std::process::exit` with the status once `service::run` returns.

## How it was found

Left open by macro-inc/macro#9867 ("lingers until stdin closes ... left for a
separate fix"); reproduced by the new integration test on unfixed code.

## Prevention

`tests/service_exit.rs` spawns the binary with a failing config and stdin held
open and asserts it exits with status 1 within 10 s. A process whose exit is
someone's signal exits explicitly rather than relying on runtime drop.

## Prior art

macro-inc/macro#9867 fixed the fatal event and signal exits but left this path.
