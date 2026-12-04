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
source: enriched
---

# fix(analytics): link mobile email captures to desktop signups

[#9342](https://github.com/macro-inc/macro/pull/9342), merged 2026-11-02.

## Symptom

A mobile ad visitor who submitted an email and later signed up on desktop appeared to be an unrelated direct visit.

## Root cause

The mobile event was captured anonymously and the welcome link discarded campaign parameters.

## Fix

Identify the normalized mobile capture before recording the submission and preserve allowlisted attribution through the welcome link. Read those parameters during desktop signup to associate the later flow.

## How it was found

_not recorded_

## Prevention

`utilMobileCaptureIdentity.test.ts`, `utilMobileSignup.test.ts`, and the web `mobileCaptureIdentity.test.ts` and `signupAttribution.test.ts` cover capture identity and attribution transfer.

## Prior art

None found.
