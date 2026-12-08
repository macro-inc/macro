---
pr: 885
title: "fix(email-service): Swagger typegen fix"
date: 2026-01-09
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/api/email/drafts/add_attachment.rs"
  - "rust/cloud-storage/email_service/src/api/email/drafts/remove_attachment.rs"
severity: user-facing
source: enriched
---

# fix(email-service): Swagger typegen fix

[#885](https://github.com/macro-inc/macro/pull/885), merged 2026-01-09.

## Symptom

Swagger type generation failed for email draft attachments.

## Root cause

The OpenAPI operations in `email_service/src/api/email/drafts/add_attachment.rs` and `remove_attachment.rs` omitted their `PathParams` declarations.

## Fix

Both path parameter structs now derive `IntoParams`, and both OpenAPI operations register `params(PathParams)`. The generated description can now include the draft and attachment IDs where applicable.

## How it was found

The PR body identifies a Swagger type-generation error.

## Prevention

No new regression test added.

## Prior art

None found.
