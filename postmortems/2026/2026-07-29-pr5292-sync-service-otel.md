---
pr: 5292
title: "fix: sync service otel"
date: 2026-07-29
area: "repo"
crates:
  - "analytics-proxy"
  - "sync-service"
paths:
  - ".github/actions/setup-rust/action.yml"
  - ".github/workflows/deploy_web_app.yml"
  - ".github/workspace-dep-closures.json"
  - "services/analytics-proxy/wrangler.jsonc"
  - "services/sync-service/src/cf_worker.rs"
  - "services/sync-service/src/dss_internal.rs"
  - "services/sync-service/src/secrets.rs"
  - "services/sync-service/wrangler.toml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_web_app.rs"
severity: user-facing
source: enriched
---

# fix: sync service otel

[#5292](https://github.com/macro-inc/macro/pull/5292), merged 2026-07-29.

## Symptom

_not recorded_

## Root cause

`pass_to_durable_object` in `cf_worker.rs` tried to set headers on the inbound request. The sync service also read deployed secret bindings as plain environment variables.

## Fix

`cf_worker.rs` clones the request into a mutable copy before setting `traceparent`. `dss_internal.rs` and `secrets.rs` prefer secret bindings with a variable fallback. The Worker and deployment configuration also set the OTLP endpoints and web exporter environment.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
