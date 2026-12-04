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
source: backfilled
---

# fix(crm): refuse blocking a domain that hides your own mailbox

[#11167](https://github.com/macro-inc/macro/pull/11167), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

A domain exclusion that covers a connected mailbox also excludes every thread in that mailbox from CRM. Own-company contacts are already omitted during contact capture, so using the blocklist to exclude colleagues can unexpectedly empty the email views.

## Fix

- Refuse team exclusions covering any current member's primary connected mailbox, and personal exclusions covering the caller's mailbox. Match exact domains and parent domains using the existing subdomain rule.
- Apply the guard to privacy settings, the SDK endpoint, and company actions that create an equivalent exclusion. Keep domain policy in the domain layer and check scoped mailbox facts within the existing privacy transaction.
- Preserve the existing HTTP 400 message contract and SDK error passthrough. Show the reason beside the settings input and beside existing matching entries, with separate company and personal-provider explanations.
- Keep existing entries removable and preserve the thread-veto rule and own-domain contact filtering.

Desktop and phone previews confirm that company and personal-provider refusals appear beside the input, existing matching entries show the corresponding removable note, and child and unrelated domains remain addable in both scopes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/privacy/preview-adapters.ts`
- `apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts`
- `apps/web/src/features/crm/queries/email-privacy.test.ts`
- `apps/web/src/lib/service-clients/service-storage/crm-email-privacy.test.ts`
- `packages/sdk/tests/crm-blocked-domain.test.ts`

## Prior art

_not recorded_
