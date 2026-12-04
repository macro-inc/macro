---
pr: 5876
title: "fix(web): disable onboarding in just run_local unless --enable-onboarding"
date: 2026-08-27
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/setup/flow/useOnboardingV4Flag.ts"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "apps/web/src/routes/Root.tsx"
  - "tooling/just/xtask.just"
  - "tooling/xtask/crates/xtask_local/src/local.rs"
  - "tooling/xtask/crates/xtask_local/src/local/cli.rs"
  - "tooling/xtask/crates/xtask_local/src/local/cli/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/e2e.rs"
  - "tooling/xtask/crates/xtask_local/src/local/frontend.rs"
  - "tooling/xtask/crates/xtask_local/src/local/stack.rs"
severity: user-facing
source: backfilled
---

# fix(web): disable onboarding in just run_local unless --enable-onboarding

[#5876](https://github.com/macro-inc/macro/pull/5876), merged 2026-08-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Make is so that just run local by default does not enable onboarding, but you can use --enable-onboarding if you need

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
