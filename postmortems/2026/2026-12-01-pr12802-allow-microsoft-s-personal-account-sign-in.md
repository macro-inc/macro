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
source: backfilled
---

# fix(auth): allow Microsoft's personal-account sign-in origins in FusionAuth

[#12802](https://github.com/macro-inc/macro/pull/12802), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Signing in with a personal Microsoft account ended on "Sign-in failed": Microsoft's personal-account pages (`https://login.live.com`, `https://account.live.com`) send the browser back to FusionAuth, which rejected them as `invalid_origin`, the failure #9139 fixed for Google. This lists both, and `https://login.microsoft.com`, which fails the same way less often, with the origins every stack shares. It takes effect when the manually dispatched `Deploy FusionAuth Instance` runs for dev, then prod.

The only changed field in `pulumi preview --diff` is the Macro application's `authorizedOriginUrls`. Pulumi diffs it by position because FusionAuth stores it sorted. Compared as sets against each stack's state, it gains exactly these three origins (dev 27 → 30, prod 18 → 21) and loses none. The prod `system-config` update has no field changes (existing drift).

<details><summary>dev</summary>

```
    ~ fusionauth:index/fusionAuthApplication:FusionAuthApplication: (update)
      ~ oauthConfiguration: {
          ~ authorizedOriginUrls: [
              ~ [0]: "http://localhost:3000" => "https://auth-service-dev.macro.com"
              ~ [1]: "http://localhost:3001" => "https://platform.openai.com"
              ~ [2]: "http://localhost:3002" => "https://platform.claude.com"
              ~ [3]: "http://localhost:3003" => "https://console.anthropic.com"
              ~ [4]: "http://localhost:3004" => "https://accounts.google.com"
              ~ [5]: "http://localhost:3005" => "https://login.microsoftonline.com"
              + [6]: "https://login.microsoft.com"
              + [7]: "https://login.live.com"
              + [8]: "https://account.live.com"
              ~ [9]: "http://localhost:3009" => "https://dev-gateway.macro.com"
              ~ [10]: "http://localhost:5173" => "http://localhost:3000"
              ~ [11]: "http://localhost:8084" => "http://localhost:3001"
              ~ [12]: "https://accounts.google.com" => "http://localhost:3002"
              ~ [13]: "https://auth-service-dev.macro.com" => "http://localhost:3003"
              ~ [14]: "https://chat.openai.com" => "http://localhost:3004"
              ~ [15]: "https://chatgpt.com" => "http://localhost:3005"
              ~ [16]: "https://claude.ai" => "http://localhost:3006"
              ~ [17]: "https://console.anthropic.com" => "http://localhost:3007"
              ~ [18]: "https://cursor.com" => "http://localhost:3008"
              ~ [19]: "https://dashboarddev.macro.com" => "http://localhost:3009"
              ~ [20]: "https://dev-gateway.macro.com" => "https://dev.macro.com"
              ~ [21]: "https://dev.macro.com" => "http://localhost:8084"
              ~ [22]: "https://github.com" => "http://localhost:5173"
              ~ [23]: "https://login.microsoftonline.com" => "https://dashboarddev.macro.com"
              ~ [24]: "https://platform.claude.com" => "https://github.com"
              ~ [25]: "https://platform.openai.com" => "https://claude.ai"
              ~ [2

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/12802)._

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
