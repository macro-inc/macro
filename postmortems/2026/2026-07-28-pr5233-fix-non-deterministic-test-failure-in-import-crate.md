---
pr: 5233
title: "fix(ci): fix non-deterministic test failure in import crate"
date: 2026-07-28
area: "ci"
crates:
  - "import"
paths:
  - "crates/import/src/domain/service.rs"
  - "crates/import/src/domain/service/test.rs"
severity: ci
source: backfilled
---

# fix(ci): fix non-deterministic test failure in import crate

[#5233](https://github.com/macro-inc/macro/pull/5233), merged 2026-07-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Sort imported Notion document properties by name explicitly instead of relying on serde_json::Map's iteration order, which depends on the ambient preserve_order Cargo feature and can differ between build invocations.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
