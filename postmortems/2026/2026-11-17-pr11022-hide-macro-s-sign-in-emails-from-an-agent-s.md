---
pr: 11022
title: "fix(email): hide Macro's sign-in emails from an agent's program"
date: 2026-11-17
area: "email"
crates:
  - "code_execution"
  - "document_storage_service"
  - "email_service"
  - "macro_authorization"
  - "models_email"
paths:
  - "Cargo.lock"
  - "crates/code_execution/AGENTS.md"
  - "crates/macro_authorization/AGENTS.md"
  - "crates/macro_authorization/Cargo.toml"
  - "crates/macro_authorization/src/inbound.rs"
  - "crates/macro_authorization/src/inbound/axum.rs"
  - "crates/macro_authorization/src/inbound/axum/program_json.rs"
  - "crates/macro_authorization/src/inbound/axum/program_json/test.rs"
  - "crates/macro_authorization/src/lib.rs"
  - "crates/models_email/AGENTS.md"
  - "crates/models_email/Cargo.toml"
  - "crates/models_email/src/lib.rs"
  - "crates/models_email/src/sign_in_email.rs"
  - "crates/models_email/src/sign_in_email/test.rs"
  - "docs/architecture/email.md"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/Cargo.toml"
  - "services/document_storage_service/src/api.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/api.rs"
  - "services/email_service/src/api/email/messages/eml.rs"
  - "services/email_service/src/api/sign_in_email_test.rs"
severity: user-facing
source: enriched
---

# fix(email): hide Macro's sign-in emails from an agent's program

[#11022](https://github.com/macro-inc/macro/pull/11022), merged 2026-11-17.

## Symptom

Programmatic email reads could expose sensitive sign-in material.

## Root cause

Program and human email reads shared the same response handling for authentication messages.

## Fix

Identify authentication mail in `models_email::sign_in_email` and redact protected material in program responses with `macro_authorization::rewrite_program_json`. Apply the program-specific restrictions in the email and storage service read paths.

## How it was found

_not recorded_

## Prevention

Add sender and template coverage in `models_email/src/sign_in_email/test.rs`, JSON rewrite tests in `macro_authorization/src/inbound/axum/program_json/test.rs`, and service tests in `email_service/src/api/sign_in_email_test.rs`.

## Prior art

- [#11015](https://github.com/macro-inc/macro/pull/11015): Restricted programmatic access to the email sign-in flow itself.
