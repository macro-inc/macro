---
pr: 452
title: "fix(soup) Add labels to email soup objects"
date: 2025-12-05
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/document_storage_service/src/api/swagger.rs"
  - "rust/cloud-storage/models_soup/src/email_thread.rs"
severity: user-facing
source: enriched
---

# fix(soup) Add labels to email soup objects

[#452](https://github.com/macro-inc/macro/pull/452), merged 2025-12-05.

## Symptom

Email thread entries in Soup omitted labels available from the email service.

## Root cause

`SoupEnrichedEmailThreadPreview` in `models_soup/src/email_thread.rs` had no labels field.

## Fix

Added `labels: Vec<SoupLabel>` and defined the Soup label representation and its enums. Registered the types in `document_storage_service/src/api/swagger.rs` so the schema exposes them.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
