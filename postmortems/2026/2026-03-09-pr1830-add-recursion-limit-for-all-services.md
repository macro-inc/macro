---
pr: 1830
title: "fix: add recursion limit for all services"
date: 2026-03-09
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/main.rs"
  - "rust/cloud-storage/connection_gateway/src/main.rs"
  - "rust/cloud-storage/contacts_service/src/main.rs"
  - "rust/cloud-storage/convert_service/src/main.rs"
  - "rust/cloud-storage/delete_document_worker/src/main.rs"
  - "rust/cloud-storage/document_cognition_service/src/main.rs"
  - "rust/cloud-storage/image_proxy_service/src/main.rs"
  - "rust/cloud-storage/notification_service/src/main.rs"
  - "rust/cloud-storage/search_processing_service/src/main.rs"
  - "rust/cloud-storage/static_file_service/src/main.rs"
  - "rust/cloud-storage/unfurl_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix: add recursion limit for all services

[#1830](https://github.com/macro-inc/macro/pull/1830), merged 2026-03-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`main.rs` files under `rust/cloud-storage/` now set the Rust crate recursion limit to 256. This raises the recursion depth available to the compiler in those service crates.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
