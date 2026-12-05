---
pr: 5553
title: "fix(ios): stop repeated re-auth on iOS \u2014 only latch definitive refresh rejections"
date: 2026-08-11
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/features/auth/Login.tsx"
  - "apps/web/src/features/auth/useSsoLogin.ts"
  - "apps/web/src/lib/core/context/user.test.ts"
  - "apps/web/src/lib/core/context/user.ts"
  - "apps/web/src/lib/core/util/fetchWithToken.spec.ts"
  - "apps/web/src/lib/core/util/fetchWithToken.ts"
  - "apps/web/src/lib/queries/auth/user-info.ts"
  - "apps/web/src/lib/queries/persistence-scopes.ts"
  - "apps/web/src/lib/queries/persistence.test.ts"
  - "apps/web/src/lib/queries/persistence.ts"
  - "apps/web/src/routes/BasePath.test.tsx"
  - "apps/web/src/routes/BasePath.tsx"
  - "apps/web/src/routes/Root.tsx"
severity: user-facing
source: enriched
---

# fix(ios): stop repeated re-auth on iOS — only latch definitive refresh rejections

[#5553](https://github.com/macro-inc/macro/pull/5553), merged 2026-08-11.

## Symptom

iOS could repeatedly redirect to login while the user still had a live session.

## Root cause

`fetchWithToken` could latch a failed refresh as unauthorized after a transient error, and auth routing could clear local state. Login reset token state before cookies changed, and cold launches could pause user-info on a false offline signal.

## Fix

`fetchWithToken.ts` narrows the refresh latch to authentication failures. Password and SSO flows reset token state after login resolves, and the user-info query runs despite the browser's offline signal.

## How it was found

The PR body describes tracing repeated login redirects to the refresh-failure latch.

## Prevention

No new regression test added.

## Prior art

- [#5143](https://github.com/macro-inc/macro/pull/5143): Introduced the refresh-failure latch implicated in the redirects.
