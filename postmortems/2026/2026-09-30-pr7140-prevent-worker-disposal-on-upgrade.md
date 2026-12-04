---
pr: 7140
title: "fix(cache-core): prevent worker disposal on upgrade"
date: 2026-09-30
area: "cache-core"
crates:
  - "cache-core"
  - "cache-turso"
  - "cache-wasm"
  - "client"
  - "turso-opfs"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/channel/Call/CallContext.tsx"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/core/util/reloadForNewerBuild.test.ts"
  - "apps/web/src/lib/core/util/reloadForNewerBuild.ts"
  - "apps/web/src/lib/core/util/upload.ts"
  - "apps/web/src/lib/graphql-cache/app-build.ts"
  - "apps/web/src/lib/graphql-cache/exchange/inspection.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/graphql-cache/host/noop-host.ts"
  - "apps/web/src/lib/graphql-cache/host/retirable-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/retirable-host.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.integration.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/graphql-cache/protocol.ts"
  - "apps/web/src/lib/graphql-cache/telemetry.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/coordinator.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/fake-cache.engine-worker.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/production-browser-wire.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/production-busy-harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/production-busy.html"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/production-cache.engine-worker.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/production-cache.file-holder-worker.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/production-harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/production-tab.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/production-takeover-harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/production-takeover.html"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/vite.config.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-coordinator-runtime.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-engine-runtime.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-engine-runtime.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-takeover.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-takeover.ts"
  - "apps/web/src/lib/graphql-cache/worker/stale-databases.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/stale-databases.ts"
  - "apps/web/src/lib/graphql-cache/worker/startup.ts"
  - "apps/web/src/lib/graphql-cache/worker/wasm-module.ts"
  - "apps/web/src/lib/graphql-cache/worker/worker-core.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/worker-core.ts"
  - "apps/web/src/lib/queries/channel/channels.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/vite-env.d.ts"
  - "apps/web/vite.base.ts"
  - "crates/client/cache-core/src/codec.rs"
  - "crates/client/cache-turso/src/lib.rs"
  - "crates/client/cache-turso/src/storage.rs"
  - "crates/client/cache-wasm/Cargo.toml"
  - "crates/client/cache-wasm/src/shell.rs"
  - "crates/client/cache-wasm/src/shell/test.rs"
  - "crates/client/turso-opfs/src/browser.rs"
  - "crates/client/turso-opfs/src/browser/test.rs"
severity: user-facing
source: backfilled
---

# fix(cache-core): prevent worker disposal on upgrade

[#7140](https://github.com/macro-inc/macro/pull/7140), merged 2026-09-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/reloadForNewerBuild.test.ts`
- `apps/web/src/lib/graphql-cache/exchange/inspection.test.ts`
- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`
- `apps/web/src/lib/graphql-cache/host/retirable-host.test.ts`
- `apps/web/src/lib/graphql-cache/host/worker-host.integration.test.ts`
- `apps/web/src/lib/graphql-cache/host/worker-host.test.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/coordinator.browser.e2e.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/fake-cache.engine-worker.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/production-browser-wire.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/production-busy-harness.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/production-busy.html`
- `apps/web/src/lib/graphql-cache/worker/browser-test/production-cache.engine-worker.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/production-cache.file-holder-worker.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/production-harness.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/production-tab.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/production-takeover-harness.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/production-takeover.html`
- `apps/web/src/lib/graphql-cache/worker/browser-test/vite.config.ts`
- `apps/web/src/lib/graphql-cache/worker/cache-coordinator-runtime.test.ts`
- `apps/web/src/lib/graphql-cache/worker/cache-engine-runtime.test.ts`

## Prior art

_not recorded_
