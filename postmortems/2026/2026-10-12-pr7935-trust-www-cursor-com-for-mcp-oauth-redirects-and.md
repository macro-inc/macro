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
source: enriched
---

# fix(mcp): trust www.cursor.com for MCP OAuth redirects and FusionAuth origins

[#7935](https://github.com/macro-inc/macro/pull/7935), merged 2026-10-12.

## Symptom

Cursor web agents could not finish MCP OAuth and saw an untrusted redirect host error.

## Root cause

The broker matched redirect hosts exactly and its defaults omitted `www.cursor.com`. FusionAuth's origin list omitted the same hostname.

## Fix

The broker adds the host to its default redirect allowlist, and `infra/stacks/fusionauth-instance/origins.ts` adds the matching browser origin.

## How it was found

Production rejection logs and a development authorization request identified the two failing checks.

## Prevention

`services/mcp_service/src/config/test.rs` verifies that the default policy permits the web agent callback.

## Prior art

- [#6084](https://github.com/macro-inc/macro/pull/6084): Introduced the redirect URI policy.
