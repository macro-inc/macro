---
pr: 1410
title: "fix: settings state for mobile"
date: 2026-02-09
area: "repo"
crates: []
paths:
  - ".env-local.enc"
  - ".env-localdev.enc"
  - "RUNNING_LOCALLY.md"
  - "docker-compose.yml"
  - "infra/stacks/authentication-service/Pulumi.dev.yaml"
  - "infra/stacks/authentication-service/Pulumi.prod.yaml"
  - "infra/stacks/authentication-service/index.ts"
  - "infra/stacks/fusionauth-instance/.gitignore"
  - "infra/stacks/fusionauth-instance/Pulumi.local.yaml"
  - "infra/stacks/fusionauth-instance/README.md"
  - "infra/stacks/fusionauth-instance/constants.ts"
  - "infra/stacks/fusionauth-instance/index.ts"
  - "infra/stacks/fusionauth-instance/justfile"
  - "infra/stacks/fusionauth-instance/kickstart/kickstart.json"
  - "js/app/packages/app/component/split-layout/components/SplitHeader.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
  - "js/app/packages/core/constant/SettingsState.tsx"
  - "js/app/packages/core/signal/layout/settings.ts"
  - "js/app/packages/core/signal/rightbar.ts"
  - "rust/cloud-storage/authentication_service/src/bin/backfill_null_macro_user_id.rs"
  - "rust/cloud-storage/authentication_service/src/config.rs"
  - "rust/cloud-storage/authentication_service/src/main.rs"
  - "rust/cloud-storage/authentication_service/src/service/fusionauth_client/mod.rs"
  - "rust/cloud-storage/authentication_service/src/service/fusionauth_client/passwordless/mod.rs"
  - "rust/cloud-storage/authentication_service/src/service/fusionauth_client/test.rs"
severity: user-facing
source: enriched
---

# fix: settings state for mobile

[#1410](https://github.com/macro-inc/macro/pull/1410), merged 2026-02-09.

## Symptom

Shared settings-state utilities did not follow the open settings view on mobile.

## Root cause

The shared state read the side-panel signal, but mobile settings were a component in the active split. `SplitHeader.tsx` handled that case separately.

## Fix

In `core/constant/SettingsState.tsx`, the shared state reads the active split on mobile and exposes matching open, close, and toggle actions. `SplitHeader.tsx` now delegates its button to the shared toggle.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
