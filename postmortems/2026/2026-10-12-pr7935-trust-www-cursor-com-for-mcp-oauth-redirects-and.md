---
pr: 7935
title: "fix(mcp): trust www.cursor.com for MCP OAuth redirects and FusionAuth origins"
date: 2026-10-12
area: "mcp"
crates:
  - "mcp_service"
paths:
  - "infra/stacks/fusionauth-instance/origins.ts"
  - "services/mcp_service/src/config.rs"
  - "services/mcp_service/src/config/test.rs"
severity: user-facing
source: backfilled
---

# fix(mcp): trust www.cursor.com for MCP OAuth redirects and FusionAuth origins

[#7935](https://github.com/macro-inc/macro/pull/7935), merged 2026-10-12.

## Symptom

_not recorded_

## Root cause

Since the redirect URI allowlist from #6084 landed on Oct 8, Cursor web agents (including the Grok bot hosted on them) can't authenticate the Macro MCP. They register `https://www.cursor.com/agents/mcp/oauth/callback`, and the broker matches hosts exactly, so the trusted `cursor.com` entry doesn't cover `www.cursor.com`. The user sees:

```
redirect_uri must be a loopback address or a trusted MCP client host
```

In prod there have been 1,038 such rejections from `www.cursor.com` since Oct 9. Prod and dev both run with the built-in default host list (no `MCP_ALLOWED_REDIRECT_HOSTS` override in their startup logs), so this has to be fixed in code.

Fixing only the broker would move the failure one hop downstream. FusionAuth checks the browser `Referer` against `authorizedOriginUrls`, and #5823 added `https://cursor.com` but not `https://www.cursor.com`. On dev, FusionAuth's authorize endpoint with `Referer: https://www.cursor.com/` returns `invalid_origin`. With `cursor.com` or `claude.ai` as the `Referer`, it continues to login.

## Fix

- `services/mcp_service/src/config.rs`: add `www.cursor.com` to `DEFAULT_MCP_ALLOWED_REDIRECT_HOSTS`. Exact-host matching is unchanged.
- `services/mcp_service/src/config/test.rs`: regression test that the default policy permits Cursor's web-agent callback on both `cursor.com` and `www.cursor.com`.
- `infra/stacks/fusionauth-instance/origins.ts`: add `https://www.cursor.com` to the local, dev, and prod origins.

## How it was found

_not recorded_

## Prevention

- Reproduced the 400 on `mcp-server-dev.macro.com/register` with the `www.cursor.com` callback; the `cursor.com` callback returns 200.
- Reproduced FusionAuth `invalid_origin` for `Referer: https://www.cursor.com/` on dev.
- `cargo test -p mcp_service`: the new test fails before the fix and passes after; 32 tests pass.
- `cargo test -p mcp_auth_proxy`: 47 passed, 4 ignored (Redis-backed).
- `just check` passes.
- Not yet tested end to end: a Cursor web-agent sign-in against a deployed build.



<div><a href="https://cursor.com/agents/bc-451f48af-499d-45d1-97dd-820f09dce682?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-451f48af-499d-45d1-97dd-820f09dce682&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
