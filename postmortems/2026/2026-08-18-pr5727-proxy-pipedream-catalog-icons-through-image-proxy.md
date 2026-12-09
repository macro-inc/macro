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
source: enriched
---

# fix(integrations): proxy pipedream catalog icons through image proxy

[#5727](https://github.com/macro-inc/macro/pull/5727), merged 2026-08-18.

## Symptom

Integration catalog icons could be blank when served from an external host.

## Root cause

The app's `require-corp` embedder policy blocked cross-origin images from hosts without
the required response headers.

## Fix

`apps/web/src/features/settings/PipedreamIntegrations.tsx` passes icon URLs through
`proxyImageUrl` in `apps/web/src/lib/core/util/imageProxy.ts`. The email image rewriter
uses the same helper for external images.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
