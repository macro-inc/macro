---
pr: 13348
title: "fix(crm): record Stop sharing from Settings in the sharing history"
date: 2026-12-03
area: "crm"
crates:
  - "crm"
  - "email_service"
  - "soup"
paths:
  - ".sqlx/query-1d0b562fa000db73a52e7ea487f57670df59a0ce4a5c6938b4035ca427cd43bd.json"
  - ".sqlx/query-b5dc53a1717e9ee259cd4ce3ca7288929a4800e5f4a58ce2de09cac60c876da6.json"
  - ".sqlx/query-bbd8ac56575257edd0f54de90aeca38f589e809428911d46d5652db887f85ba9.json"
  - ".sqlx/query-f5278b33069bc8fa3a161f20332e77fa3545d085273df4def103909c626315aa.json"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/domain/email_policy_api.rs"
  - "crates/crm/src/domain/email_privacy.rs"
  - "crates/crm/src/domain/service/email_privacy.rs"
  - "crates/crm/src/domain/service/test.rs"
  - "crates/crm/src/inbound/axum_extractors/test.rs"
  - "crates/crm/src/inbound/axum_router/email_policy.rs"
  - "crates/crm/src/inbound/axum_router/email_privacy.rs"
  - "crates/crm/src/outbound/companies_repo/email_privacy.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_policy.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_policy/api/authority.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_policy/api/preview.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_policy/history.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy/http.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy/interaction_parity.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy/linked_personal.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy/thread_exclusions.rs"
  - "crates/crm/src/outbound/companies_repo/test/helpers.rs"
  - "crates/crm/src/outbound/companies_repo/test/personal_emails.rs"
  - "crates/crm/src/outbound/companies_repo/test/population_lifecycle.rs"
  - "crates/crm/src/outbound/companies_repo/test/selected_email_policy.rs"
  - "crates/soup/src/domain/service/tests/crm_association.rs"
  - "services/email_service/src/outbound/backfill_jobs/outbox/crm/test.rs"
severity: user-facing
source: enriched
---

# fix(crm): record Stop sharing from Settings in the sharing history

[#13348](https://github.com/macro-inc/macro/pull/13348), merged 2026-12-03.

## Symptom

Stopping CRM email sharing from Settings did not appear in the sharing history.

## Root cause

The consent update disabled sharing without writing the audit event produced by the policy withdrawal path.

## Fix

In `companies_repo/email_privacy.rs`, write a withdrawal entry when the Settings action advances the consent version. Include the actor metadata and avoid a duplicate entry when sharing was already off.

## How it was found

_not recorded_

## Prevention

Add withdrawal history and attribution coverage in `crates/crm/src/outbound/companies_repo/test/email_privacy.rs` and its HTTP tests.

## Prior art

None found.
