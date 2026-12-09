---
pr: 219
title: "fix(email-service): Swagger response types"
date: 2025-11-18
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/api/email/attachments/get.rs"
  - "rust/cloud-storage/email_service/src/api/email/init.rs"
  - "rust/cloud-storage/email_service/src/api/email/links/list.rs"
  - "rust/cloud-storage/email_service/src/api/email/threads/get.rs"
  - "rust/cloud-storage/email_service/src/api/swagger.rs"
severity: user-facing
source: enriched
---

# fix(email-service): Swagger response types

[#219](https://github.com/macro-inc/macro/pull/219), merged 2025-11-18.

## Symptom

The email service OpenAPI specification advertised incorrect success response shapes for attachment retrieval, initialization, link listing, and thread retrieval.

## Root cause

The `utoipa` annotations under `email_service/src/api/email/` described attachment and thread responses as vectors and initialization and link listing as empty responses.

## Fix

Declare `GetAttachmentResponse` and `GetThreadResponse` as single objects. Declare `InitResponse` and `ListLinksResponse` for the other two endpoints, and register `Settings` in `email_service/src/api/swagger.rs`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
