---
pr: 9490
title: "fix(local): give just stack bundles the same local-only flags as run_local"
date: 2026-11-03
area: "local"
crates:
  - "web"
paths:
  - ".agents/skills/feature-flags/SKILL.md"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "apps/web/src/vite-env.d.ts"
  - "docs/development/running-locally.md"
  - "tooling/xtask/crates/xtask_local/src/local/frontend.rs"
severity: user-facing
source: enriched
---

# fix(local): give just stack bundles the same local-only flags as run_local

[#9490](https://github.com/macro-inc/macro/pull/9490), merged 2026-11-03.

## Symptom

A headless local stack disabled local default features and routes, such as database search and direct database links.

## Root cause

`LOCAL_ONLY` checked only Vite's hot-reload state, which was absent from the built static bundle.

## Fix

Set `VITE_LOCAL_ONLY` from the local stack's static build. `featureFlags.ts` recognizes the explicit setting as well as hot reload.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
