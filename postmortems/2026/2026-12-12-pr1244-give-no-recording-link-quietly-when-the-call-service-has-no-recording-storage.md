---
pr: 1244
title: "fix(agent-harness): give no recording link, quietly, when the call service has no recording storage"
date: 2026-12-12
area: "agent-harness"
crates:
  - "call_core"
paths:
  - "crates/comms/call/core/src/ports.rs"
  - "crates/comms/call/core/src/service.rs"
  - "crates/comms/call/core/src/service/test.rs"
  - "crates/comms/call/core/src/service/test/recording_urls.rs"
  - "postmortems/2026/2026-12-12-pr1244-give-no-recording-link-quietly-when-the-call-service-has-no-recording-storage.md"
severity: internal
source: written
---

# fix(agent-harness): give no recording link, quietly, when the call service has no recording storage

[#1244](https://github.com/macro-inc/macro-internal/pull/1244).

## Symptom

About 100 ERROR logs a week from agent-harness-service, "failed to presign
recording URL: recording storage not configured", on `get_call_record`
spans: every agent read of a recorded call logged one per URL.

## Root cause

The harness builds its call service for agent tools with
`None::<S3RecordingStorage>`. The `Option` storage impl bailed with an
untyped error, and the presign helpers logged every failure at ERROR, so a
deliberate configuration looked like a storage fault.

## Fix

`None` storage returns a typed `RecordingStorageNotConfigured`; the presign
helpers log it at debug and give no URL. Real signing failures still log at
ERROR. Agents still get no recording link: wiring `S3RecordingStorage` into
the harness needs the call-recording bucket name in its config and the
bucket policy on its role.

## How it was found

Production log volume by source line in `call_core`'s `service.rs`.

## Prevention

`call_core` `service/test/recording_urls.rs` records event levels with an
in-test `tracing` subscriber: no storage gives no URL and nothing above
debug; failing storage still logs an ERROR.

## Prior art

PR 11052 (`2026-11-17-pr11052-leave-presigned-recording-urls-out-of-a-program-s.md`)
left presigned recording URLs out of program reads on purpose; this keeps
the harness's missing URL quiet the same way.
