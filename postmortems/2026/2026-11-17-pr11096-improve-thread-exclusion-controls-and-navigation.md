---
pr: 11096
title: "fix(crm): improve thread exclusion controls and navigation"
date: 2026-11-17
area: "crm"
crates:
  - "crm"
  - "sdk"
  - "soup"
  - "web"
paths:
  - ".sqlx/query-a6b4f92839af596895ccab8f123c0cee0cc1f407dd01b9b1e5efcf0190302026.json"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/block-tool.ts"
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitLabel.tsx"
  - "apps/web/src/components/app/split-layout/context.ts"
  - "apps/web/src/features/block-email/component/useEmailThreadTools.tsx"
  - "apps/web/src/features/block-email/views/email-thread-parts.tsx"
  - "apps/web/src/features/block-email/views/email-thread.test.tsx"
  - "apps/web/src/features/block-email/views/mobile/email-thread.test.tsx"
  - "apps/web/src/features/block-email/views/mobile/email-thread.tsx"
  - "apps/web/src/features/crm/browser-test/privacy/bootstrap.ts"
  - "apps/web/src/features/crm/browser-test/privacy/fixture.tsx"
  - "apps/web/src/features/crm/browser-test/privacy/index.html"
  - "apps/web/src/features/crm/browser-test/privacy/navigation-fixture.tsx"
  - "apps/web/src/features/crm/browser-test/privacy/navigation-stand-ins.tsx"
  - "apps/web/src/features/crm/browser-test/privacy/preview-adapters.ts"
  - "apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/privacy/thread-menu-fixture.tsx"
  - "apps/web/src/features/crm/browser-test/privacy/vite.config.ts"
  - "apps/web/src/features/crm/browser-test/stage-requirements.tsx"
  - "apps/web/src/features/crm/components/thread-exclusion-button.tsx"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/core/email-privacy.ts"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/crm-settings.tsx"
  - "apps/web/src/features/crm/email-thread-mention.tsx"
  - "apps/web/src/features/crm/queries/email-privacy.test.ts"
  - "apps/web/src/features/crm/queries/email-privacy.ts"
  - "apps/web/src/features/crm/queries/keys.ts"
  - "apps/web/src/features/crm/thread-exclusion-adapter.ts"
  - "apps/web/src/features/crm/views/crm-settings.tsx"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.test.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/DocumentPreviewSheet.tsx"
  - "apps/web/src/lib/core/component/HoverCard.test.tsx"
  - "apps/web/src/lib/core/component/HoverCard.tsx"
  - "apps/web/src/lib/core/component/ItemPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-email-privacy.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailContributionConsent.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailContributionConsentMailboxEmail.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailContributionConsentMailboxLinkId.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailPrivacyResponse.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/getCrmEmailPrivacyParams.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/listCrmExcludedEmailThreadsParams.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/domain/email_privacy.rs"
  - "crates/crm/src/domain/service/email_privacy.rs"
  - "crates/crm/src/domain/service/test.rs"
  - "crates/crm/src/inbound/axum_extractors/test.rs"
  - "crates/crm/src/inbound/axum_router/email_privacy.rs"
  - "crates/crm/src/outbound/companies_repo/email_privacy.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy/http.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy/thread_exclusions.rs"
  - "crates/soup/src/domain/service/tests/crm_association.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/agent-guide/crm.md"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: backfilled
---

# fix(crm): improve thread exclusion controls and navigation

[#11096](https://github.com/macro-inc/macro/pull/11096), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Thread exclusions were hard to discover, appeared actionable without mailbox consent, and could not be opened from Email settings.

## Fix

- Use “Exclude thread from CRM” and “Excluded threads”, with a concise Remove action and descriptive accessible labels.
- Render excluded threads with the existing email mention, including its icon, subject, hover preview, keyboard opening, Shift-click and existing-split reuse. Use the owner-authorized list title inline and load full previews only on interaction. Keep Remove independent, and dismiss mobile settings after a successful open.
- Add an accessible exclusion toggle immediately before the desktop reminder bell. Show disabled reasons consistently in the header and menus, keep phone actions beside sharing, and allow removal after consent withdrawal. Preserve the cached exclusion state after background errors while disabling actions until a successful read.
- Keep header and settings state synchronized through the CRM query cache. Read mailbox consent through a narrow projection and exclusion state through an owner-scoped exact lookup, without loading domain lists or paging exclusions. Cancel pending owner lookups after thread writes so stale responses cannot restore removed exclusions.
- Regenerate OpenAPI and SDK contracts and update the privacy and navigation documentation.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-email/views/email-thread.test.tsx`
- `apps/web/src/features/block-email/views/mobile/email-thread.test.tsx`
- `apps/web/src/features/crm/browser-test/privacy/bootstrap.ts`
- `apps/web/src/features/crm/browser-test/privacy/fixture.tsx`
- `apps/web/src/features/crm/browser-test/privacy/index.html`
- `apps/web/src/features/crm/browser-test/privacy/navigation-fixture.tsx`
- `apps/web/src/features/crm/browser-test/privacy/navigation-stand-ins.tsx`
- `apps/web/src/features/crm/browser-test/privacy/preview-adapters.ts`
- `apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/privacy/thread-menu-fixture.tsx`
- `apps/web/src/features/crm/browser-test/privacy/vite.config.ts`
- `apps/web/src/features/crm/browser-test/stage-requirements.tsx`
- `apps/web/src/features/crm/queries/email-privacy.test.ts`
- `apps/web/src/lib/core/component/DocumentPreview.test.tsx`
- `apps/web/src/lib/core/component/HoverCard.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.test.tsx`
- `crates/soup/src/domain/service/tests/crm_association.rs`

## Prior art

_not recorded_
