---
pr: 1202
title: "fix(macrod): run without telemetry instead of panicking on an unsupported OTLP protocol"
date: 2026-12-12
area: "macrod"
crates:
  - "macrod_cli"
paths:
  - "crates/ai/macrod/cli/src/telemetry.rs"
  - "crates/ai/macrod/cli/src/telemetry/test.rs"
severity: user-facing
source: written
---

# fix(macrod): run without telemetry instead of panicking on an unsupported OTLP protocol

[#1202](https://github.com/macro-inc/macro-internal/pull/1202).

## Symptom

macrod panicked on every start when `OTEL_EXPORTER_OTLP_PROTOCOL` held a value
other than `grpc` or `http/protobuf` (e.g. `http/json`), and the desktop app
restarted it forever.

## Root cause

`Exporter::from_environment` treated an unknown protocol as fatal (`expect`),
and `install` `expect`ed the exporter build. The desktop app launches macrod
with the user's login-shell environment, so OTel settings meant for another
tool reach it.

## Fix

An unknown protocol or an exporter that fails to build prints a warning on
stderr and macrod runs without span export.

## How it was found

Reading the code: both `expect`s sit on the service start path.

## Prevention

Unit tests in `telemetry/test.rs` cover an unsupported protocol and an
unbuildable endpoint. Optional telemetry never stops a process from starting.

## Prior art

_not recorded_: no earlier postmortem or fix in macrod's telemetry setup.
