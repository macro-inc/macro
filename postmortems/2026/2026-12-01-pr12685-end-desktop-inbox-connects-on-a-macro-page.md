---
pr: 12685
title: "fix(email): end desktop inbox connects on a Macro page"
date: 2026-12-01
area: "email"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/email.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/inbox-link-return.html"
  - "apps/web/src/features/auth/EmailAuth.test.tsx"
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/features/auth/tests/inbox-link-deep-link.test.tsx"
  - "apps/web/src/lib/core/email-link/desktop-return-page.test.ts"
  - "apps/web/src/lib/core/email-link/desktop-return-page.ts"
  - "apps/web/src/lib/core/email-link/index.ts"
  - "apps/web/src/lib/core/email-link/native-link.test.ts"
  - "apps/web/src/lib/core/email-link/return-layout.test.ts"
  - "apps/web/src/lib/core/email-link/return-layout.ts"
  - "apps/web/src/lib/tauri/navigation.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/settings.ts"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/vite.base.ts"
  - "docs/agent-guide/login.md"
severity: user-facing
source: enriched
---

# fix(email): end desktop inbox connects on a Macro page

[#12685](https://github.com/macro-inc/macro/pull/12685), merged 2026-12-01.

## Symptom

After desktop Gmail or Outlook sign-in, the browser could remain on the provider's last page even as the desktop app resumed.

## Root cause

The desktop inbox connection returned directly to a custom-scheme callback with no browser completion page.

## Fix

The flow first opens `inbox-link-return.html`, which launches the native callback and provides a manual Return to Macro action. The app records handled link IDs so a repeated callback only brings it forward.

## How it was found

_not recorded_

## Prevention

`desktop-return-page.test.ts`, `native-link.test.ts`, and `inbox-link-deep-link.test.tsx` cover the return route and native handling.

## Prior art

- [#8172](https://github.com/macro-inc/macro/pull/8172): Established the desktop Gmail return path.
