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
source: enriched
---

# fix(email): return desktop Gmail consent to the app

[#8172](https://github.com/macro-inc/macro/pull/8172), merged 2026-10-19.

## Symptom

Adding a Gmail account on desktop opened consent in the webview and could return to a
local webview URL without completing the connection.

## Root cause

The desktop link flow reused the web path and derived its callback origin from the
webview.

## Fix

`apps/web/src/lib/core/email-link/` uses system-browser authentication with a desktop
deep-link callback for Gmail and Calendar. `apps/web/src/features/auth/EmailAuth.tsx`
uses the authenticated callback to provision the link and restore the saved layout and
URL state.

## How it was found

_not recorded_

## Prevention

The PR records regression coverage for desktop callback selection, browser launch
failure, and web and mobile behavior. The bundle lists
`apps/web/src/lib/core/email-link/native-link.test.ts`.

## Prior art

None found.
