---
pr: 8467
title: "fix(call): restore call import tests after the provider and event merges"
date: 2026-10-21
area: "call"
crates:
  - "call"
paths:
  - "crates/call/src/domain/imports/test.rs"
  - "crates/call/src/outbound/pg_imported_call_repo/test.rs"
severity: user-facing
source: enriched
---

# fix(call): restore call import tests after the provider and event merges

[#8467](https://github.com/macro-inc/macro/pull/8467), merged 2026-10-21.

## Symptom

The call crate's tests failed to compile and blocked the CI test job.

## Root cause

The fixtures still converted strings into `ExternalCallId` after its conversion API changed and constructed `CallImportServiceImpl` without its new broker argument.

## Fix

In `call/src/domain/imports/test.rs`, fixtures construct the newtype directly. In `call/src/outbound/pg_imported_call_repo/test.rs`, the fixture supplies `NoopMacroEventBroker`.

## How it was found

The shared CI test job failed on open pull requests.

## Prevention

`call/src/domain/imports/test.rs` and `call/src/outbound/pg_imported_call_repo/test.rs` update the existing fixtures.

## Prior art

- [#8458](https://github.com/macro-inc/macro/pull/8458): Added the event broker argument the import test needed.
