---
pr: 786
title: "fix: missing uuid feature flag schemars"
date: 2026-01-05
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/Cargo.toml"
severity: user-facing
source: enriched
---

# fix: missing uuid feature flag schemars

[#786](https://github.com/macro-inc/macro/pull/786), merged 2026-01-05.

## Symptom

Building or checking `models_search` and `document_storage_service` could fail because `Uuid` did not implement `JsonSchema`.

## Root cause

The `schemars` workspace dependency in `rust/cloud-storage/Cargo.toml` enabled `chrono04` but omitted `uuid1`.

## Fix

`rust/cloud-storage/Cargo.toml` enables the `uuid1` feature on `schemars`. That exposes the `JsonSchema` implementation for UUID fields.

## How it was found

The error occurred while running Cargo build and check in the two crates.

## Prevention

No new regression test added.

## Prior art

None found.
