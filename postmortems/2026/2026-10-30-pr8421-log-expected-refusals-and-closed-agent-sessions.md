---
pr: 8421
title: "fix(observability): log expected refusals and closed agent sessions below ERROR"
date: 2026-10-30
area: "observability"
crates:
  - "access_requests"
  - "agent_egress"
  - "authentication_service"
  - "crm"
  - "databases"
  - "document_storage_service"
  - "forms"
  - "messages"
  - "teams"
paths:
  - "crates/access_requests/src/domain/service.rs"
  - "crates/access_requests/src/inbound/axum_router.rs"
  - "crates/agent_egress/src/domain/service.rs"
  - "crates/agent_egress/src/inbound/axum_router.rs"
  - "crates/agent_egress/src/outbound/session_authority.rs"
  - "crates/crm/src/domain/service.rs"
  - "crates/crm/src/inbound/axum_router/get_contact_by_email.rs"
  - "crates/databases/src/domain/service.rs"
  - "crates/databases/src/inbound/axum_router.rs"
  - "crates/databases/src/inbound/axum_router/saved_queries.rs"
  - "crates/forms/src/domain/service.rs"
  - "crates/forms/src/inbound/axum_router/responses.rs"
  - "crates/messages/src/domain/service.rs"
  - "crates/teams/src/domain/customer_repo.rs"
  - "crates/teams/src/domain/model.rs"
  - "crates/teams/src/domain/team_service.rs"
  - "crates/teams/src/domain/team_service/test.rs"
  - "crates/teams/src/outbound/customer_repo.rs"
  - "crates/teams/src/outbound/customer_repo/test.rs"
  - "services/authentication_service/src/api/link/gmail.rs"
  - "services/authentication_service/src/api/mobile_welcome_email.rs"
  - "services/document_storage_service/src/api/documents/get_document_processing_result.rs"
severity: user-facing
source: enriched
---

# fix(observability): log expected refusals and closed agent sessions below ERROR

[#8421](https://github.com/macro-inc/macro/pull/8421), merged 2026-10-30.

## Symptom

Production error logs included expected access refusals and closed agent session requests.

## Root cause

Tracing sites recorded routine caller and session outcomes at error severity.

## Fix

Access request and agent egress paths lower the severity for expected outcomes. Related authentication and team paths also distinguish expected refusals from unexpected failures.

## How it was found

Production log review identified recurring expected error messages.

## Prevention

No new regression test added.

## Prior art

- [#7901](https://github.com/macro-inc/macro/pull/7901): Lowered severity for an earlier set of expected auth and access failures.
