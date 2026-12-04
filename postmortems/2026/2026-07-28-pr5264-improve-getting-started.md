---
pr: 5264
title: "fix: improve getting started"
date: 2026-07-28
area: "repo"
crates:
  - "authentication_service"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/features/getting-started/getting-started-rows.tsx"
  - "apps/web/src/features/getting-started/getting-started.tsx"
  - "services/authentication_service/Cargo.toml"
  - "services/authentication_service/src/api/webhooks/user/create_user_webhook.rs"
  - "services/authentication_service/src/service/user/support_channel_welcome.rs"
  - "services/authentication_service/src/service/user/support_channel_welcome/test.rs"
severity: user-facing
source: enriched
---

# fix: improve getting started

[#5264](https://github.com/macro-inc/macro/pull/5264), merged 2026-07-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Remove descriptions from the visible Getting Started action rows and add a tutorial action that opens `InteractiveOnboardingModal`. Simplify the authentication service's welcome-message flow and stop passing the starter guide from `create_user_webhook.rs`.

## How it was found

_not recorded_

## Prevention

`services/authentication_service/src/service/user/support_channel_welcome/test.rs` changes alongside the simplified welcome flow.

## Prior art

None found.
