---
pr: 11667
title: "fix(analytics): count CompleteRegistration only for new accounts"
date: 2026-11-23
area: "analytics"
crates:
  - "authentication_service"
  - "cal"
  - "document_storage_service"
  - "macro_cache_client"
  - "marketing"
  - "model"
  - "web"
paths:
  - "apps/marketing/index.html"
  - "apps/marketing/src/app/routes/RouteMobileSignupSent.test.tsx"
  - "apps/marketing/src/app/routes/RouteMobileSignupSent.tsx"
  - "apps/marketing/src/app/utils/metaHost.test.ts"
  - "apps/marketing/src/app/utils/metaHost.ts"
  - "apps/marketing/src/app/utils/utilAnalytic.ts"
  - "apps/marketing/src/app/utils/utilCta.tsx"
  - "apps/marketing/src/features/marketing/components/DemoBookingDialog.test.tsx"
  - "apps/marketing/start.html"
  - "apps/web/src/features/auth/create-app-auth-context.ts"
  - "apps/web/src/features/auth/mobile-signup-lead.test.ts"
  - "apps/web/src/features/auth/mobile-signup-lead.ts"
  - "apps/web/src/features/auth/queries/auth-requests.ts"
  - "apps/web/src/features/auth/useSsoLogin.ts"
  - "apps/web/src/lib/analytics/analytics.test.ts"
  - "apps/web/src/lib/analytics/analytics.ts"
  - "apps/web/src/lib/analytics/metaClickIds.test.ts"
  - "apps/web/src/lib/analytics/metaClickIds.ts"
  - "apps/web/src/lib/analytics/metaHost.test.ts"
  - "apps/web/src/lib/analytics/metaHost.ts"
  - "apps/web/src/lib/analytics/signupCompletion.test.ts"
  - "apps/web/src/lib/core/auth/email.ts"
  - "crates/cal/src/outbound/analytics_client.rs"
  - "crates/macro_cache_client/src/auth.rs"
  - "crates/model/src/authentication/webhooks.rs"
  - "crates/model/src/authentication/webhooks/test.rs"
  - "services/authentication_service/src/api.rs"
  - "services/authentication_service/src/api/login/passwordless.rs"
  - "services/authentication_service/src/api/login/sso.rs"
  - "services/authentication_service/src/api/login/sso/tests.rs"
  - "services/authentication_service/src/api/webhooks/user/create_user_webhook.rs"
  - "services/authentication_service/src/api/webhooks/user/create_user_webhook/test.rs"
  - "services/authentication_service/src/server.rs"
  - "services/authentication_service/src/service/user/mod.rs"
  - "services/authentication_service/src/service/user/signup_meta.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(analytics): count CompleteRegistration only for new accounts

[#11667](https://github.com/macro-inc/macro/pull/11667), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

CompleteRegistration was firing for actions that do not create an account. The mobile desktop-link form and a booked demo both sent that standard event, so ad sets optimizing for it learned from those submits rather than from new accounts. Some of those events also came from non-production hosts using the production pixel.

## Fix

```
mobile link form / demo booking
        |
        v
   Meta Lead  (pixel, and the Conversions API for a demo)

account created (user.create webhook, same moment as PostHog sign_up)
        |
        v
   one CompleteRegistration
        event_id = signup:{profile id}
        the browser pixel repeats it with the same id when signed_up=true
        Meta dedupes the pair
```

A login or a returning session does not carry signed_up=true and does not hit user.create, so it sends no CompleteRegistration.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/marketing/src/app/routes/RouteMobileSignupSent.test.tsx`
- `apps/marketing/src/app/utils/metaHost.test.ts`
- `apps/marketing/src/features/marketing/components/DemoBookingDialog.test.tsx`
- `apps/web/src/features/auth/mobile-signup-lead.test.ts`
- `apps/web/src/lib/analytics/analytics.test.ts`
- `apps/web/src/lib/analytics/metaClickIds.test.ts`
- `apps/web/src/lib/analytics/metaHost.test.ts`
- `apps/web/src/lib/analytics/signupCompletion.test.ts`
- `services/authentication_service/src/api/login/sso/tests.rs`

## Prior art

_not recorded_
