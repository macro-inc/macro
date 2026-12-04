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
source: backfilled
---

# fix(call): restore call import tests after the provider and event merges

[#8467](https://github.com/macro-inc/macro/pull/8467), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

`main` doesn't compile the `call` crate's tests, so the `test` job fails on every open PR (e.g. #8463). #8431 made `ExternalCallId` a plain newtype without `TryFrom<String>`, and #8458 gave `CallImportServiceImpl` a second field, the event broker. Each passed CI before the other merged.

## Fix

- `crates/call/src/domain/imports/test.rs`: build the id as `ExternalCallId(..)`.
- `crates/call/src/outbound/pg_imported_call_repo/test.rs`: pass `NoopMacroEventBroker`, as the neighbouring test already does.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
