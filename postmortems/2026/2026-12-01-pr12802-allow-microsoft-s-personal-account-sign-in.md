---
pr: 12802
title: "fix(auth): allow Microsoft's personal-account sign-in origins in FusionAuth"
date: 2026-12-01
area: "auth"
crates:
  - "mcp_auth_proxy"
paths:
  - "infra/stacks/fusionauth-instance/origins.ts"
  - "services/mcp_auth_proxy/README.md"
severity: internal
source: enriched
---

# fix(auth): allow Microsoft's personal-account sign-in origins in FusionAuth

[#12802](https://github.com/macro-inc/macro/pull/12802), merged 2026-12-01.

## Symptom

Signing in with a personal Microsoft account could end with a sign-in failure and `invalid_origin`.

## Root cause

The shared authorized origins omitted origins used by personal-account sign-in before the browser returned to the identity service.

## Fix

`infra/stacks/fusionauth-instance/origins.ts` adds the three observed sign-in origins. The proxy README documents their role in the handoff.

## How it was found

The OAuth failure identified an invalid origin during the browser handoff.

## Prevention

No new regression test added.

## Prior art

- [#9139](https://github.com/macro-inc/macro/pull/9139): Fixed the same invalid-origin failure for Google sign-in.
