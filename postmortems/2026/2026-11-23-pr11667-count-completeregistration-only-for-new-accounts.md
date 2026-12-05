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
source: enriched
---

# fix(analytics): count CompleteRegistration only for new accounts

[#11667](https://github.com/macro-inc/macro/pull/11667), merged 2026-11-23.

## Symptom

The signup analytics event counted demo bookings and desktop-link form submissions as account registrations. Some events used the production pixel outside production.

## Root cause

The marketing conversion paths reused `CompleteRegistration` for actions that did not create an account.

## Fix

The marketing forms and booking paths emit Lead. The create-user webhook emits `CompleteRegistration` for new human production accounts, and the accompanying signup pixel uses the same event ID for deduplication.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4965](https://github.com/macro-inc/macro/pull/4965): Added the server-side registration conversion event.
- [#9342](https://github.com/macro-inc/macro/pull/9342): Connected mobile capture to later desktop signup attribution.
