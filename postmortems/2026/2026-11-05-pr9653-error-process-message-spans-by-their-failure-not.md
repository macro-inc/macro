---
pr: 9653
title: "fix(convert): error process_message spans by their failure, not cleanup"
date: 2026-11-05
area: "convert"
crates:
  - "convert_service"
paths:
  - "Cargo.lock"
  - "deny.toml"
  - "services/convert_service/AGENTS.md"
  - "services/convert_service/Cargo.toml"
  - "services/convert_service/src/process/convert.rs"
  - "services/convert_service/src/process/test.rs"
severity: user-facing
source: enriched
---

# fix(convert): error process_message spans by their failure, not cleanup

[#9653](https://github.com/macro-inc/macro/pull/9653), merged 2026-11-05.

## Symptom

A conversion batch triggered the internal span error alert with cleanup errors for folders that did not exist.

## Root cause

Early `process_message` failures could run cleanup before a job directory was created. Error-level cleanup logs marked the span as failed.

## Fix

Treat an already absent directory as an expected cleanup outcome in `convert.rs`. Let the result of processing determine span error status and log cleanup diagnostics below error level.

## How it was found

The PR body ties monitored span errors to missing-directory cleanup logs in a conversion batch.

## Prevention

`convert_service` adds `process_message` span status tests.

## Prior art

None found.
