---
pr: 11120
title: "fix(email-e2e): hold service ports, raise the open-file limit and retry image downloads"
date: 2026-11-17
area: "email-e2e"
crates:
  - "email_e2e"
  - "gmail_emulator"
  - "outlook_emulator"
  - "sync-service"
paths:
  - ".github/workflows/email_e2e.yml"
  - "crates/email_e2e/AGENTS.md"
  - "crates/email_e2e/src/aws.rs"
  - "crates/email_e2e/src/bin/email_e2e_stacks.rs"
  - "crates/email_e2e/src/focus.rs"
  - "crates/email_e2e/src/host.rs"
  - "crates/email_e2e/src/host/test.rs"
  - "crates/email_e2e/src/lambda.rs"
  - "crates/email_e2e/src/lib.rs"
  - "crates/email_e2e/src/macro_services.rs"
  - "crates/email_e2e/src/recording_proxy.rs"
  - "crates/email_e2e/src/stack.rs"
  - "crates/email_e2e/src/stack/calendar_reads.rs"
  - "crates/email_e2e/src/tls.rs"
  - "crates/gmail_emulator/src/lib.rs"
  - "crates/outlook_emulator/src/lib.rs"
  - "docker/sync-service.Dockerfile"
  - "services/sync-service/AGENTS.md"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/email_e2e_opensearch.sh"
severity: user-facing
source: enriched
---

# fix(email-e2e): hold service ports, raise the open-file limit and retry image downloads

[#11120](https://github.com/macro-inc/macro/pull/11120), merged 2026-11-17.

## Symptom

Email end-to-end CI could exhaust local ports and file descriptors, or fail on a transient build download.

## Root cause

The harness released the service port before starting the API, allowing the recording proxy to bind the same address and forward to itself. The affected downloads also lacked retries.

## Fix

`crates/email_e2e/src/host.rs` reserves service ports until spawn and adds host diagnostics and open-file limit handling. Build paths retry transient image and tool downloads.

## How it was found

CI reported `EADDRINUSE` and `EMFILE`, and a local self-proxy reproduction opened thousands of sockets.

## Prevention

`crates/email_e2e/src/host/test.rs` covers host port reservation and diagnostics.

## Prior art

None found.
