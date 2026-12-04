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
source: backfilled
---

# fix(email): preserve custom HTML signatures when editing

[#8872](https://github.com/macro-inc/macro/pull/8872), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

Editing an imported HTML signature through Quill can flatten nested tables,
drop layout styles, and add visible borders. Saving that result changes the
signature used in future emails.

## Fix

- Keep custom HTML intact with Preview, Rich text, and HTML views. Ask before
  converting a custom layout to rich text, and preserve complex pasted HTML.
- Share a sanitized, isolated signature preview between settings and the
  composer. Save and import return to the saved preview; image uploads stop
  updating editors that have been unmounted.
- Show saved signatures on phones while keeping editing on desktop, using
  the existing settings controls and styling.
- Complete save, import, and clear actions across account-list refreshes,
  without discarding a newer draft started while a request finishes.
- Fix the duplicated service address in inbox-settings polling requests.
- Trace signature actions through the settings write and account refresh.
- Add browser regression coverage and update the settings walkthrough.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/browser-test/signatures/fixture.tsx`
- `apps/web/src/features/settings/browser-test/signatures/index.html`
- `apps/web/src/features/settings/browser-test/signatures/playwright.config.ts`
- `apps/web/src/features/settings/browser-test/signatures/public/social.svg`
- `apps/web/src/features/settings/browser-test/signatures/sample.ts`
- `apps/web/src/features/settings/browser-test/signatures/services.ts`
- `apps/web/src/features/settings/browser-test/signatures/signature.browser.e2e.ts`
- `apps/web/src/features/settings/browser-test/signatures/vite.config.ts`
- `apps/web/src/features/settings/components/signature-form.test.tsx`
- `apps/web/src/lib/queries/email/settings.test.ts`
- `apps/web/src/lib/service-clients/service-email/client.test.ts`

## Prior art

_not recorded_
