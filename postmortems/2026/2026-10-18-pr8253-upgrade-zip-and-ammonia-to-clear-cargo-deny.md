---
pr: 8253
title: "fix(deps): upgrade zip and ammonia to clear cargo-deny advisories"
date: 2026-10-18
area: "deps"
crates:
  - "convert_service"
  - "docx_unzip_handler"
  - "workspace-hack"
paths:
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/workspace-hack/Cargo.toml"
  - "deny.toml"
  - "services/convert_service/src/process/test.rs"
  - "services/docx_unzip_handler/src/service/document/unzip.rs"
severity: user-facing
source: enriched
---

# fix(deps): upgrade zip and ammonia to clear cargo-deny advisories

[#8253](https://github.com/macro-inc/macro/pull/8253), merged 2026-10-18.

## Symptom

The workspace dependency audit failed on advisories for ZIP extraction and HTML sanitization.

## Root cause

The manifest resolved affected `zip` and `ammonia` releases, and the archive upload extractor used the affected ZIP extraction path.

## Fix

Upgrade the workspace ZIP dependency to 9.0.5 and ammonia to 4.1.8, and update callers for fallible ZIP entry names. Regenerate dependency metadata and scope the ZIP advisory exceptions to the remaining Swagger UI build dependency.

## How it was found

_not recorded_

## Prevention

Update `deny.toml` for the scoped build-only exceptions while retaining the dependency audit.

## Prior art

None found.
