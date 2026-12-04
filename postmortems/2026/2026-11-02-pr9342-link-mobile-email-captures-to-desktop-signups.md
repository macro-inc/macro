---
pr: 9342
title: "fix(analytics): link mobile email captures to desktop signups"
date: 2026-11-02
area: "analytics"
crates:
  - "authentication_service"
  - "marketing"
  - "web"
paths:
  - "apps/marketing/src/app/components/forms/FormMobileSignup.tsx"
  - "apps/marketing/src/app/utils/utilAnalytic.ts"
  - "apps/marketing/src/app/utils/utilBaseUrl.test.ts"
  - "apps/marketing/src/app/utils/utilBaseUrl.ts"
  - "apps/marketing/src/app/utils/utilDeferredPosthog.test.ts"
  - "apps/marketing/src/app/utils/utilDeferredPosthog.ts"
  - "apps/marketing/src/app/utils/utilMobileCaptureIdentity.test.ts"
  - "apps/marketing/src/app/utils/utilMobileCaptureIdentity.ts"
  - "apps/marketing/src/app/utils/utilMobileSignup.test.ts"
  - "apps/marketing/src/app/utils/utilMobileSignup.ts"
  - "apps/web/src/features/auth/context/auth-context.tsx"
  - "apps/web/src/features/auth/create-app-auth-context.ts"
  - "apps/web/src/features/auth/primitives/mobile-signup.ts"
  - "apps/web/src/features/auth/tests/fake-auth-context.ts"
  - "apps/web/src/features/auth/views/mobile-web-signup-view.test.tsx"
  - "apps/web/src/lib/analytics/analytics.test.ts"
  - "apps/web/src/lib/analytics/analytics.ts"
  - "apps/web/src/lib/analytics/mobileCaptureIdentity.test.ts"
  - "apps/web/src/lib/analytics/mobileCaptureIdentity.ts"
  - "apps/web/src/lib/analytics/signupAttribution.test.ts"
  - "apps/web/src/lib/analytics/signupAttribution.ts"
  - "apps/web/src/lib/queries/auth/mobile-welcome-email.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "apps/web/src/routes/Root.tsx"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/mobile_welcome_email.rs"
severity: user-facing
source: backfilled
---

# fix(analytics): link mobile email captures to desktop signups

[#9342](https://github.com/macro-inc/macro/pull/9342), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

A phone ad click that left an email could not be matched to the later desktop signup. `mobile_signup_submitted` was captured on an anonymous person, and the email's desktop link dropped every campaign parameter, so the laptop session looked like a direct visit.

## Fix

```
ad landing (phone)                         email                              laptop
utm_* + click id -> identify(email) then   POST /mobile-welcome-email  ->  /app/signup?utm_*&signup_flow=mobile_email
                    mobile_signup_submitted allowlisted params only         cookie, then PostHog person properties
                                                                            merge email person into the account id
```

The auth service copies only known ad parameters onto the link and always sets `signup_flow=mobile_email`. Unsafe or overlong values are dropped. The web app stores that set before the identity-provider redirect removes the query string, writes it onto the PostHog person when the account is identified, and then drops the cookie so a later account on the same browser does not inherit the campaign.

In PostHog, filter `sign_up` by the person properties `signup_flow` = `mobile_email` and `utm_source` (or `$initial_utm_source`). Those properties are set when the desktop session identifies, which is after the server emits `sign_up`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/marketing/src/app/utils/utilBaseUrl.test.ts`
- `apps/marketing/src/app/utils/utilDeferredPosthog.test.ts`
- `apps/marketing/src/app/utils/utilMobileCaptureIdentity.test.ts`
- `apps/marketing/src/app/utils/utilMobileSignup.test.ts`
- `apps/web/src/features/auth/tests/fake-auth-context.ts`
- `apps/web/src/features/auth/views/mobile-web-signup-view.test.tsx`
- `apps/web/src/lib/analytics/analytics.test.ts`
- `apps/web/src/lib/analytics/mobileCaptureIdentity.test.ts`
- `apps/web/src/lib/analytics/signupAttribution.test.ts`

## Prior art

_not recorded_
