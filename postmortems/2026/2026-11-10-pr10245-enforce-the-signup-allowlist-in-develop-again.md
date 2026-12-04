---
pr: 10245
title: "fix(auth): enforce the signup allowlist in develop again"
date: 2026-11-10
area: "auth"
crates:
  - "authentication_service"
paths:
  - "docs/agent-guide/login.md"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/README.md"
  - "services/authentication_service/src/config.rs"
  - "services/authentication_service/src/config/test.rs"
severity: user-facing
source: enriched
---

# fix(auth): enforce the signup allowlist in develop again

[#10245](https://github.com/macro-inc/macro/pull/10245), merged 2026-11-10.

## Symptom

The hosted Develop auth service accepted signups outside its configured allowlist.

## Root cause

 `Config::signup_policy_for_environment` forced the bypass on for Develop regardless of
its environment setting.

## Fix

`services/authentication_service/src/config.rs` passes the configured bypass into signup
policy. With the bypass off, Develop uses the internal domain and configured allowlist
and fails config validation if the list is missing.

## How it was found

_not recorded_

## Prevention

`services/authentication_service/src/config/test.rs` tests Develop allow, deny, and
missing-list behavior, plus permissive Production and Local behavior.

## Prior art

- [#7561](https://github.com/macro-inc/macro/pull/7561): Introduces the forced Develop bypass.
