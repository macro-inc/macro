---
pr: 8604
title: "fix(auth): keep the login hint through hosted Google sign-in on the web"
date: 2026-10-23
area: "auth"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/auth/useSsoLogin.test.ts"
  - "apps/web/src/features/auth/useSsoLogin.ts"
severity: user-facing
source: backfilled
---

# fix(auth): keep the login hint through hosted Google sign-in on the web

[#8604](https://github.com/macro-inc/macro/pull/8604), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

Google sign-in was causing a redirect loop on Safari and Firefox. Users would complete OAuth successfully but get bounced back to the sign-in page instead of entering the app. The email-code flow worked because it sets the login hint itself.

The root cause is the login-hint gate from #8349, which made the app check identity on load only when a JS-visible login hint exists. The hosted Google OAuth return sets HttpOnly cookies only, so browsers without the hint (fresh profiles, private windows, or signed-out sessions) never probe identity and show sign-in again.

## Fix

- Call `syncLoginStorage(true)` in `useSsoLogin` before the hosted SSO redirect, leaving the login hint so the returning load checks the new session instead of showing sign-in again
- Add test coverage verifying the hint is set for hosted SSO but not for session-code redemption (which enables the identity check itself)
- Document the login-hint requirement before hosted SSO redirects in the web app's agent guide


<div><a href="https://cursor.com/agents/bc-e7b1c27d-e47f-4ad9-b6d1-6545670df27c?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-e7b1c27d-e47f-4ad9-b6d1-6545670df27c&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/auth/useSsoLogin.test.ts`

## Prior art

_not recorded_
