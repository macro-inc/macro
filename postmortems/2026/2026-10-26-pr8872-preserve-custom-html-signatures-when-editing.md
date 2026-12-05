---
pr: 8872
title: "fix(email): preserve custom HTML signatures when editing"
date: 2026-10-26
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-compose/components/signature-preview.tsx"
  - "apps/web/src/features/settings/SignatureEditor.tsx"
  - "apps/web/src/features/settings/SignatureSection.tsx"
  - "apps/web/src/features/settings/browser-test/signatures/fixture.tsx"
  - "apps/web/src/features/settings/browser-test/signatures/index.html"
  - "apps/web/src/features/settings/browser-test/signatures/playwright.config.ts"
  - "apps/web/src/features/settings/browser-test/signatures/public/social.svg"
  - "apps/web/src/features/settings/browser-test/signatures/sample.ts"
  - "apps/web/src/features/settings/browser-test/signatures/services.ts"
  - "apps/web/src/features/settings/browser-test/signatures/signature.browser.e2e.ts"
  - "apps/web/src/features/settings/browser-test/signatures/vite.config.ts"
  - "apps/web/src/features/settings/components/signature-form.test.tsx"
  - "apps/web/src/features/settings/components/signature-form.tsx"
  - "apps/web/src/features/settings/components/signature-workspace.tsx"
  - "apps/web/src/features/settings/core/signature-html.ts"
  - "apps/web/src/features/settings/email-settings.tsx"
  - "apps/web/src/lib/core/util/safeFetch.ts"
  - "apps/web/src/lib/queries/email/mail-accounts.ts"
  - "apps/web/src/lib/queries/email/settings.test.ts"
  - "apps/web/src/lib/queries/email/settings.ts"
  - "apps/web/src/lib/service-clients/service-email/client.test.ts"
  - "apps/web/src/lib/service-clients/service-email/client.ts"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(email): preserve custom HTML signatures when editing

[#8872](https://github.com/macro-inc/macro/pull/8872), merged 2026-10-26.

## Symptom

Editing and saving a custom HTML signature could alter nested tables, lose layout styles, or add visible borders.

## Root cause

Signature editing routed imported HTML through Quill, which transformed the source during editing.

## Fix

Settings preserve HTML in preview and source modes and confirm conversion to rich text. `signature-preview.tsx` shares an isolated sanitized renderer with the composer, and mutation completion survives account-list remounts.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/browser-test/signatures/signature.browser.e2e.ts` covers signature editing and preview, and `apps/web/src/features/settings/components/signature-form.test.tsx` updates form coverage.

## Prior art

None found.
