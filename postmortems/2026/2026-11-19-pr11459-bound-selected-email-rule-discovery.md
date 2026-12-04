---
pr: 11459
title: "fix(crm): bound selected email rule discovery"
date: 2026-11-19
area: "crm"
crates:
  - "agent_harness_service"
  - "ai_tools"
  - "crm"
  - "document_storage_service"
  - "email"
  - "email_service"
  - "sdk"
  - "soup"
  - "web"
paths:
  - ".sqlx/query-05ccd3b8b636432a4d11321419eaf12cadda9675175b1db018b823935168eaba.json"
  - ".sqlx/query-194e15419d43a429fb2c6702e164b24be53f324dc490f5c1f3b62da49cede147.json"
  - ".sqlx/query-388259dd2e87d2c9dd37e6b28b39c5d1567661c8337451db4361e8b934bd1f1d.json"
  - ".sqlx/query-73e98a011362a2d403cf246537dbbe4052ffd3b3c3a2c7d89567578e7df71526.json"
  - ".sqlx/query-ea69e9940828de5fc6049ea20628103e6864726e7fb6de49fd8d9b6799b1036d.json"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/ai_tools/AGENTS.md"
  - "crates/ai_tools/src/build_context.rs"
  - "crates/crm/AGENTS.md"
  - "crates/crm/Cargo.toml"
  - "crates/crm/src/domain.rs"
  - "crates/crm/src/domain/email_policy_api.rs"
  - "crates/crm/src/domain/email_rule_discovery.rs"
  - "crates/crm/src/domain/email_rule_discovery/core.rs"
  - "crates/crm/src/domain/email_rule_discovery/ports.rs"
  - "crates/crm/src/domain/email_rule_discovery/test.rs"
  - "crates/crm/src/domain/model.rs"
  - "crates/crm/src/domain/service/email_policy_api.rs"
  - "crates/crm/src/inbound/axum_router.rs"
  - "crates/crm/src/lib.rs"
  - "crates/crm/src/outbound.rs"
  - "crates/crm/src/outbound/companies_repo/email_policy/authoring.rs"
  - "crates/crm/src/outbound/companies_repo/email_policy/mutations.rs"
  - "crates/crm/src/outbound/companies_repo/email_policy/mutations/test.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_policy/api.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_policy/api/limits.rs"
  - "crates/crm/src/outbound/email_rule_discovery.rs"
  - "crates/crm/src/outbound/email_rule_discovery/test.rs"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/models/error.rs"
  - "crates/email/src/domain/ports.rs"
  - "crates/email/src/domain/service/followup.rs"
  - "crates/email/src/domain/service/previews.rs"
  - "crates/email/src/inbound/axum/axum_impls.rs"
  - "crates/email/src/inbound/axum/axum_impls/test.rs"
  - "crates/email/src/outbound/email_pg_repo.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/selection_contacts.sql"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/test.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/test/selected.rs"
  - "crates/email/src/outbound/email_pg_repo/preview.rs"
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/inbound/axum_router.rs"
  - "crates/soup/src/inbound/axum_router/tests.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/agent-guide/ai-chat.md"
  - "docs/design/crm-selective-email-contribution.md"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/crm-email-privacy/email-privacy.ts"
  - "packages/sdk/src/entities/crm-email-privacy/email-rules.ts"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/cognition/server.rs"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/server.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/composition/api.rs"
severity: user-facing
source: backfilled
---

# fix(crm): bound selected email rule discovery

[#11459](https://github.com/macro-inc/macro/pull/11459), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Live contact/company rules can repeat large unmatched address expansions in the Team email probe and page. In the private million-thread fixture, the existing expanded-policy path timed out at ten seconds for 100 selected contributors; bounded discovery completed in 436–447 ms. Policy authoring also needs the same limits so an oversized definition cannot activate successfully and immediately break teammates' email reads.

This is a dormant hardening increment. The selective-contribution flag stays off; no activation, migration or new index is included.

## Fix

CRM owns one discovery core over factual storage operations. It resolves each shared live source once, preserves each contributor's visibility, and returns either the complete mailbox-contact set or a named resource error. The Team probe and page reuse that set inside their existing snapshot. All-mail reads bypass discovery and retain their SQL.

The same core checks a proposed replacement together with the team's other active selected policies. Validation is read-only; replacement checks under its existing locks before saving or granting, and refusal rolls back identity, history transfer, audit and idempotency changes. Withdrawal and switching to all-mail bypass this admission step.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/soup/src/inbound/axum_router/tests.rs`

## Prior art

_not recorded_
