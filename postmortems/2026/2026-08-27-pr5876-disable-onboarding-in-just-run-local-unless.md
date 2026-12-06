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
source: enriched
---

# fix(web): disable onboarding in just run_local unless --enable-onboarding

[#5876](https://github.com/macro-inc/macro/pull/5876), merged 2026-08-27.

## Symptom

Signing into the local stack could open onboarding by default.

## Root cause

The local frontend launcher did not set an explicit off value for the onboarding flag.

## Fix

The local CLI adds `--enable-onboarding` and passes the choice to Vite as `VITE_ENABLE_ONBOARDING_V4`. `Root.tsx` also honors the explicit off override before mounting interactive onboarding.

## How it was found

_not recorded_

## Prevention

`xtask_local/src/local/cli/test.rs` checks that onboarding defaults to off and can be enabled from the command line.

## Prior art

None found.
