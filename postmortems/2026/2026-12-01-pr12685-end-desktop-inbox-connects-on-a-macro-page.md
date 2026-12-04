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
source: backfilled
---

# fix(email): end desktop inbox connects on a Macro page

[#12685](https://github.com/macro-inc/macro/pull/12685), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A desktop Gmail or Outlook connect redirected the browser straight to `macro:///inbox-link-callback`, so the browser handed the link to the app and kept the provider's last page (Microsoft's spinning account picker) on screen, which looked unfinished. The consent now returns to `/app/inbox-link-return.html` on the web origin, which, like the connector flow's browser page, says how the connect ended (finished, canceled, expired, needs admin approval, email permissions not granted, or failed), opens the app itself with the same callback query, and keeps **Return to Macro** for a browser that blocks or dismisses the hand-off; the app ignores that callback when it arrives a second time, so a later click only brings the app forward. Web and phone connects are unchanged, and the auth service accepts the page through its existing return URL check for the app's own origins.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/auth/EmailAuth.test.tsx`
- `apps/web/src/features/auth/tests/inbox-link-deep-link.test.tsx`
- `apps/web/src/lib/core/email-link/desktop-return-page.test.ts`
- `apps/web/src/lib/core/email-link/native-link.test.ts`
- `apps/web/src/lib/core/email-link/return-layout.test.ts`
- `apps/web/tests/email-e2e/ledger/manifest/settings.ts`
- `apps/web/tests/email-e2e/ledger/waivers.tsv`

## Prior art

_not recorded_
