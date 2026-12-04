---
pr: 5727
title: "fix(integrations): proxy pipedream catalog icons through image proxy"
date: 2026-08-18
area: "integrations"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/PipedreamIntegrations.tsx"
  - "apps/web/src/lib/core/email/proxy-email-images.ts"
  - "apps/web/src/lib/core/util/imageProxy.ts"
severity: user-facing
source: backfilled
---

# fix(integrations): proxy pipedream catalog icons through image proxy

[#5727](https://github.com/macro-inc/macro/pull/5727), merged 2026-08-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Route Pipedream catalog icon URLs through the image proxy service so they render under the app's COEP (require-corp) policy instead of being blocked as cross-origin resources.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
