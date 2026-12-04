---
pr: 11048
title: "fix(image-proxy): refuse scoped agent credentials"
date: 2026-11-17
area: "image-proxy"
crates:
  - "agent_correlation"
  - "image_proxy_service"
paths:
  - "Cargo.lock"
  - "crates/agent_correlation/AGENTS.md"
  - "crates/agent_correlation/src/inbound.rs"
  - "services/image_proxy_service/AGENTS.md"
  - "services/image_proxy_service/Cargo.toml"
  - "services/image_proxy_service/src/api.rs"
  - "services/image_proxy_service/src/api/context.rs"
  - "services/image_proxy_service/src/api/test.rs"
  - "services/image_proxy_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(image-proxy): refuse scoped agent credentials

[#11048](https://github.com/macro-inc/macro/pull/11048), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Every image proxy route fetches what its caller names: `GET /image-proxy/proxy?url=` fetches any URL, and `GET /image-proxy/logos?domain=` fetches any domain's icon. Whatever a caller puts in the URL leaves with the fetch.

These routes authenticate with `UserOrInternal`, which admits the scoped credential that agent code holds in a suggestion generation or a run that sends nothing. The service checked no scope. Its gateway prefix shares a host and port with the SDK's services, so a scoped program's sandbox can reach it.

## Fix

This is the boundary for the image proxy: the service refuses the credential by its signed claim (`agent_scope`), whatever else the request carries. The code-execution sandbox's fetch checks (#11042) only raise the bar.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
