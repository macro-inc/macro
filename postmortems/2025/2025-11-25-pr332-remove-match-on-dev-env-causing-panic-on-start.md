---
pr: 332
title: "fix(dcs): remove match on dev env causing panic on start"
date: 2025-11-25
area: "dcs"
crates: []
paths:
  - "rust/cloud-storage/document_cognition_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(dcs): remove match on dev env causing panic on start

[#332](https://github.com/macro-inc/macro/pull/332), merged 2025-11-25.

## Symptom

The document cognition service could panic at startup in the develop environment.

## Root cause

The startup condition in `rust/cloud-storage/document_cognition_service/src/main.rs` included `Environment::Develop` in the branch that serializes tool schemas using `.expect("tool schemas")`.

## Fix

`main` now enters the tool schema branch only in `Environment::Local`. Develop startup skips that branch.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
