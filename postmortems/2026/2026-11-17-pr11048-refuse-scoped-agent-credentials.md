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
source: enriched
---

# fix(image-proxy): refuse scoped agent credentials

[#11048](https://github.com/macro-inc/macro/pull/11048), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

The image proxy accepted scoped agent credentials through its shared request authentication without checking the signed scope.

## Fix

Add `refuse_signed_scopes` middleware in `agent_correlation/src/inbound.rs` and attach it to image proxy routes. Reject credentials with a signed agent scope before processing the fetch.

## How it was found

_not recorded_

## Prevention

The image proxy tests add `a_scoped_credential_is_refused_every_fetch`.

## Prior art

None found.
