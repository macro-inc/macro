---
pr: 12144
title: "fix(crm): point archived companies' blacklist domains at the company"
date: 2026-11-25
area: "crm"
crates:
  - "crm"
  - "macro_db_client"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-6cbf07ae0161c65161a6709bf00ae0af2d3e5dc7131d0cad5ed74dba6fc8e949.json"
  - "apps/web/src/features/crm/browser-test/privacy/preview-adapters.ts"
  - "apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts"
  - "apps/web/src/features/crm/core/email-privacy.ts"
  - "apps/web/src/features/crm/queries/email-privacy.test.ts"
  - "apps/web/src/features/crm/queries/email-privacy.ts"
  - "apps/web/src/features/crm/views/email-privacy.test.tsx"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailPrivacySettings.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailPrivacySettingsArchivedTeamDomains.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/crm/src/domain/email_privacy.rs"
  - "crates/crm/src/domain/service/email_privacy.rs"
  - "crates/crm/src/domain/service/test.rs"
  - "crates/crm/src/outbound/companies_repo/email_privacy.rs"
  - "crates/crm/src/outbound/companies_repo/test/blocked_domains.rs"
  - "crates/macro_db_client/migrations/20261125081204_crm_companies_hidden_team_index.sql"
  - "docs/agent-guide/crm.md"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/tests/crm-email-privacy.test.ts"
severity: user-facing
source: enriched
---

# fix(crm): point archived companies' blacklist domains at the company

[#12144](https://github.com/macro-inc/macro/pull/12144), merged 2026-11-25.

## Symptom

Removing a team blacklist domain belonging to an archived CRM company failed with a generic resource conflict.

## Root cause

The server refused removal while the company was archived, but `email-privacy.tsx` showed the normal removal action without the domain's company state.

## Fix

The CRM email privacy response maps those domains to archived companies for authorized administrators. The web row explains the archive and opens the company so it can be restored first.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/views/email-privacy.test.tsx`, `apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts`, and `crates/crm/src/outbound/companies_repo/test/blocked_domains.rs` cover archived-domain behavior.

## Prior art

None found.
