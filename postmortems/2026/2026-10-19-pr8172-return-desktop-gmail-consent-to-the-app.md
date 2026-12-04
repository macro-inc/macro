---
pr: 8172
title: "fix(email): return desktop Gmail consent to the app"
date: 2026-10-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/lib/core/email-link/index.ts"
  - "apps/web/src/lib/core/email-link/native-link.test.ts"
  - "apps/web/src/lib/core/email-link/return-layout.ts"
  - "docs/agent-guide/login.md"
severity: user-facing
source: backfilled
---

# fix(email): return desktop Gmail consent to the app

[#8172](https://github.com/macro-inc/macro/pull/8172), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

Adding a second Gmail account on desktop followed the web flow: it built `original_url` from the webview origin and navigated the webview to Google. The callback therefore targeted a local webview URL instead of returning to the desktop app.

[Original task](https://macro.com/app/task/01a14635-7b99-7303-80e4-556e69636adc)

## Fix

- Open desktop Gmail/calendar consent with the existing system-browser authentication helper and `macro:///inbox-link-callback` as the return URL.
- Keep provisioning in the existing authenticated callback and restore the saved split layout, query, and hash after completion.
- Surface browser-launch failures and trace the launch boundary by opaque link ID.
- Add regression coverage for desktop callback selection, launch failures, backend limits, and preserved web/mobile behavior; update the desktop connection guidance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/email-link/native-link.test.ts`

## Prior art

_not recorded_
