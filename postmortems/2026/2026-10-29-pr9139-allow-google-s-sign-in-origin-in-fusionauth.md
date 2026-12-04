---
pr: 9139
title: "fix(auth): allow Google's sign-in origin in FusionAuth"
date: 2026-10-29
area: "auth"
crates:
  - "authentication_service"
  - "mcp_auth_proxy"
paths:
  - "infra/stacks/fusionauth-instance/origins.ts"
  - "services/authentication_service/AGENTS.md"
  - "services/mcp_auth_proxy/README.md"
severity: internal
source: enriched
---

# fix(auth): allow Google's sign-in origin in FusionAuth

[#9139](https://github.com/macro-inc/macro/pull/9139), merged 2026-10-29.

## Symptom

Some Google sign-ins ended on a raw sign-in failure page. The OAuth redirect received `invalid_origin` and no authorization code.

## Root cause

`fusionauth-instance/origins.ts` did not authorize the origin from which the Google sign-in page handed the browser back to the identity service.

## Fix

The shared origin list includes the Google accounts origin. The service guide documents the missing-code signal and points to the shared origins configuration.

## How it was found

A dev request reproduced the failure with Google's referrer. Production redirect logs showed the same invalid-origin error.

## Prevention

No new regression test added.

## Prior art

None found.
