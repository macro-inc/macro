---
pr: 13958
title: "fix(crm): resume email sync when restoring a company"
date: 2026-12-04
area: "crm"
crates:
  - "crm"
paths:
  - ".sqlx/query-4d7eefd1d9a38a74e921f364476d4055be2c32043d947d762d3ee3ff74117a1d.json"
  - ".sqlx/query-4e3effac6700a953e16c5b0d559fa539b7eb1362ea6b192f589feeed6982061f.json"
  - ".sqlx/query-c0cb3defb4b3b286e8c2ef1d3ed7a0f6f5fdf854726834290cc11efcba8e86e0.json"
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/archive/archive.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/archive/host-preview.tsx"
  - "apps/web/src/features/crm/browser-test/archive/preview-adapters.ts"
  - "apps/web/src/features/crm/components/record-visibility-action.tsx"
  - "apps/web/src/features/crm/crm-hide-action.ts"
  - "apps/web/src/features/crm/queries/companies.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/setCompanyHiddenRequest.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/databases/crm/core/src/companies_repo.rs"
  - "crates/databases/crm/core/src/service.rs"
  - "crates/databases/crm/core/src/service/test.rs"
  - "crates/databases/crm/inbound/src/axum_router/set_company_hidden.rs"
  - "crates/databases/crm/outbound/src/companies_repo.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/blocked_domains.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/email_policy/source_changes.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/set_company_hidden.rs"
  - "docs/agent-guide/crm.md"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/crm/company.ts"
  - "postmortems/2026/2026-12-04-pr13958-resume-email-sync-when-restoring-a-company.md"
severity: user-facing
source: written
---

# fix(crm): resume email sync when restoring a company

## Symptom

Restoring an archived company left its emails and its people's emails unavailable, with no control in the app to resume sync.

## Root cause

Archive atomically disabled email sync and hid the company. Restore only cleared the hidden flag, expecting a separate sync control that had since been removed. The frontend patched visibility without rereading populated detail queries, retaining the old sync flag.

## Fix

Restore enables sync in the same transaction unless a company domain or its parent is explicitly blocked for the team. It uses the existing consent-aware history scheduler to recover mail received while archived. Repeated restores do not restart history work. Open record details are reread after restore so their email lists recover without a reload. Personal consent and admin authorization remain unchanged.

## How it was found

An archive/restore walkthrough exposed the missing recovery path; inspection confirmed the asymmetric database writes.

## Prevention

SQLx regressions cover restored sync and history scheduling, exact and parent-domain blocks, team isolation, absent consent, and retry behavior. Service tests cover both archive and restore authorization; existing archive and contact-cascade checks remain. A desktop/phone browser regression fails with the old refresh path and checks that keyboard restoration displays Recent emails and Emails without reloading.

## Prior art

- [#13649](https://github.com/macro-inc/macro/pull/13649): Explained unavailable record emails but left company restoration unresolved.
- [#8045](https://github.com/macro-inc/macro/pull/8045): Removed the company sync control; recovery must preserve explicit exclusions and personal consent.
- [#12144](https://github.com/macro-inc/macro/pull/12144): Directed archived-domain recovery to Restore, requiring archive-induced exclusions to be distinguished from explicit blocks.
- [#4205](https://github.com/macro-inc/macro/pull/4205): Stale cached email results require checking company and person lists after visibility changes.
