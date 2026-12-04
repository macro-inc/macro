---
pr: 5823
title: "fix(mcp): allow cursor.com as a FusionAuth OAuth origin"
date: 2026-08-21
area: "mcp"
crates: []
paths:
  - "infra/stacks/fusionauth-instance/origins.ts"
severity: internal
source: backfilled
---

# fix(mcp): allow cursor.com as a FusionAuth OAuth origin

[#5823](https://github.com/macro-inc/macro/pull/5823), merged 2026-08-21.

## Symptom

_not recorded_

## Root cause

Cursor web cannot complete Macro MCP OAuth. FusionAuth reads the browser `Referer` against `authorizedOriginUrls`. That list comes from `ALLOWED_ORIGINS()` and already includes `https://claude.ai` and `https://chatgpt.com`. It does not include `https://cursor.com`.

A live request to `https://auth.macro.com/oauth2/authorize` with `Referer: https://cursor.com/` returns:

```
error=invalid_request
error_reason=invalid_origin
error_description=Invalid origin uri https://cursor.com
```

The same request with `Referer: https://claude.ai/` continues the Google login redirect. That is the exact Cursor web error.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- Hit prod `https://auth.macro.com/oauth2/authorize` with `Referer: https://cursor.com/`. FusionAuth redirected to the MCP callback with `Invalid origin uri https://cursor.com`.
- Same URL with `Referer: https://claude.ai/` continued to `/oauth2/redirect`.
- MCP metadata and `/mcp` preflight already return `access-control-allow-origin: https://cursor.com`.
- A parse of `origins.ts` confirms `https://cursor.com` is in the local, dev, and prod arrays.

The live FusionAuth check will stay red until this stack is applied. I did not apply Pulumi.


<div><a href="https://cursor.com/agents/bc-9f882877-7533-44b9-9249-5c70d1e144bf?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-9f882877-7533-44b9-9249-5c70d1e144bf&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
