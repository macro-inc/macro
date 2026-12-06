---
pr: 9885
title: "fix(auth): return to invites and deep links after sign-in"
date: 2026-11-06
area: "auth"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/auth.tsx"
  - "apps/web/src/features/auth/core/post-auth-target.test.ts"
  - "apps/web/src/features/auth/core/post-auth-target.ts"
  - "apps/web/src/features/auth/useSsoLogin.ts"
  - "apps/web/src/features/onboarding/onboarding.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(auth): return to invites and deep links after sign-in

[#9885](https://github.com/macro-inc/macro/pull/9885), merged 2026-11-06.

## Symptom

After sign-in, invitees could land on Home or generic onboarding instead of the team invite or deep link they opened.

## Root cause

Login did not consume the `redirect` parameter, and the desktop SSO callback did not preserve it.

## Fix

`post-auth-target.ts` sanitizes and resolves a return destination. `auth.tsx` uses that target across sign-in and onboarding, and `useSsoLogin.ts` carries the redirect through the desktop callback.

## How it was found

Analysis of invite funnel events showed drop-off at sign-in and before the onboarding step that redisplayed invitations.

## Prevention

`apps/web/src/features/auth/core/post-auth-target.test.ts` covers selection and propagation of post-auth destinations.

## Prior art

None found.
