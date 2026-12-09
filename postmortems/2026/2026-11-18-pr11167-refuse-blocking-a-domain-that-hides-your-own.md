---
pr: 11167
title: "fix(crm): refuse blocking a domain that hides your own mailbox"
date: 2026-11-18
area: "crm"
crates:
  - "crm"
  - "sdk"
  - "web"
paths:
  - ".agents/skills/git/SKILL.md"
  - ".sqlx/query-0114f3738a3ea8a265e0a1089168d6873135764a7555ca18d5efd5d75e33c330.json"
  - ".sqlx/query-61bd099882527f0fa9cb02767b00a294055c6bbb2001dd377ddbb7f72a09dc92.json"
  - ".sqlx/query-744675370c40c280b5aff5e27635065e3544b459d0501488d9c075023be6303a.json"
  - ".sqlx/query-a4f8008ce88238920772a0eb823e9a83b941bbbd99ce2d7509ae33ff33c8fb7f.json"
  - ".sqlx/query-bae008023140857a801ff16fd6ff2ab01514fd86d12870bcca9a310b1f3ef5d1.json"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/privacy/preview-adapters.ts"
  - "apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts"
  - "apps/web/src/features/crm/core/email-privacy.ts"
  - "apps/web/src/features/crm/queries/email-privacy.test.ts"
  - "apps/web/src/features/crm/queries/email-privacy.ts"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/src/lib/service-clients/service-storage/client.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-email-privacy.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-email-privacy.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-errors.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailPrivacySettings.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailPrivacySettingsPersonalDomainWarnings.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailPrivacySettingsTeamDomainWarnings.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/mailboxDomainConflict.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/domain/companies_repo.rs"
  - "crates/crm/src/domain/email_privacy.rs"
  - "crates/crm/src/domain/email_privacy/mailbox_domains.rs"
  - "crates/crm/src/domain/email_privacy/mailbox_domains/test.rs"
  - "crates/crm/src/domain/model.rs"
  - "crates/crm/src/domain/service.rs"
  - "crates/crm/src/domain/service/test.rs"
  - "crates/crm/src/inbound/axum_router.rs"
  - "crates/crm/src/inbound/axum_router/blocked_domains.rs"
  - "crates/crm/src/inbound/toolset.rs"
  - "crates/crm/src/outbound/companies_repo.rs"
  - "crates/crm/src/outbound/companies_repo/email_privacy.rs"
  - "crates/crm/src/outbound/companies_repo/email_privacy/lock_mailbox_domains.sql"
  - "crates/crm/src/outbound/companies_repo/email_privacy/mailbox_domains.sql"
  - "crates/crm/src/outbound/companies_repo/test/blocked_domains.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy/http.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy/http/mailbox_domains.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/agent-guide/crm.md"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/crm/namespace.ts"
  - "packages/sdk/tests/crm-blocked-domain.test.ts"
severity: user-facing
source: enriched
---

# fix(crm): refuse blocking a domain that hides your own mailbox

[#11167](https://github.com/macro-inc/macro/pull/11167), merged 2026-11-18.

## Symptom

Blocking a domain in CRM could hide every email thread in a connected mailbox when that
domain covered the mailbox itself.

## Root cause

The exclusion veto applied to mailbox addresses, but domain creation did not check the
affected user's or team's connected mailbox domains.

## Fix

`crates/crm/src/domain/email_privacy/mailbox_domains` checks the scoped mailbox domains
within the privacy transaction. Settings and equivalent company and SDK actions reject
the exclusion, and `apps/web/src/features/crm/views/email-privacy.tsx` displays the
reason while allowing removal of existing entries.

## How it was found

_not recorded_

## Prevention

`crates/crm/src/domain/email_privacy/mailbox_domains/test.rs` and the company repository
privacy tests cover domain matching and scoped refusals.
`apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts` covers notices
and removal, and `packages/sdk/tests/crm-blocked-domain.test.ts` covers SDK errors.

## Prior art

None found.
