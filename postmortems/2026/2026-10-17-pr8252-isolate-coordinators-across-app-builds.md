---
pr: 8252
title: "fix(cache): isolate coordinators across app builds"
date: 2026-10-17
area: "cache"
crates:
  - "web"
paths:
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/coordinator.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/production-tab.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/production-takeover-harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-takeover.ts"
severity: user-facing
source: enriched
---

# fix(cache): isolate coordinators across app builds

[#8252](https://github.com/macro-inc/macro/pull/8252), merged 2026-10-17.

## Symptom

After a deployment, drafting an email forward could fail with an unknown GraphQL schema type.

## Root cause

A new tab could share the old build's coordinator if the SharedWorker script URL stayed the same, sending new fragments to an older engine.

## Fix

In `coordinator-page-adapter.ts`, the worker name includes the build timestamp used for registration. Per-build coordinators still use the same persisted database identity and its ownership arbitration.

## How it was found

An email forward failure during draft saving supplied the incompatible schema error.

## Prevention

`coordinator-page-adapter.test.ts` checks worker-name isolation with an unchanged script URL. `browser-test/coordinator.browser.e2e.ts` exercises newer-build takeover and rejection of older builds.

## Prior art

None found.
