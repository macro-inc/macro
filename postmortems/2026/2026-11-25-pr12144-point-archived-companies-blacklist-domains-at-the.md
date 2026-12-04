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
source: backfilled
---

# fix(crm): point archived companies' blacklist domains at the company

[#12144](https://github.com/macro-inc/macro/pull/12144), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Archiving a company turns its email sync off, and that lists its domains on the **Team blacklist** in CRM settings. Those rows looked like any other, but the server refuses to remove a domain while its company is archived, so an admin's **Remove** always failed with a generic **Resource conflict** toast, and nothing said why or what to do.

## Fix

Archived companies' domains stay on the team list by design, so this PR marks those rows and points them at the company, which is where **Restore** lives.

- **Response.** The email privacy response gains `archived_team_domains`, a map from domain to company id, for the team domains that come from an archived company. Archived companies are visible only to team admins and owners, so the service leaves the map empty for members, next to where it already sets `can_remove_team_domains` by role.
- **Rows.** For an admin, such a row says its company is archived and offers **Open company** (Restore the company first to remove this domain) instead of a **Remove** that can't work. A member's row is unchanged: members can't see archived companies and can't remove team domains. Wording follows how the app treats an archived contact whose company is archived ("Restore the company first", **Open company**).
- **Stale lists.** A remove the server still refuses (409, for a list read before the company was archived) shows "This domain's company is archived. Restore the company first to remove this domain." instead of **Resource conflict**.
- **Open company** opens the company in a split with the same navigation the rest of CRM uses, and closes the email sharing dialog first when it was opened from there.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/privacy/preview-adapters.ts`
- `apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts`
- `apps/web/src/features/crm/queries/email-privacy.test.ts`
- `apps/web/src/features/crm/views/email-privacy.test.tsx`
- `packages/sdk/tests/crm-email-privacy.test.ts`

## Prior art

_not recorded_
