---
pr: 2797
title: "fix(local): running locally audience and env vars"
date: 2026-04-23
area: "local"
crates: []
paths:
  - ".env-local.enc"
  - "infra/stacks/fusionauth-instance/justfile"
  - "justfile"
severity: user-facing
source: backfilled
---

# fix(local): running locally audience and env vars

[#2797](https://github.com/macro-inc/macro/pull/2797), merged 2026-04-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- just run_local now auto-patches .env with correct local FusionAuth values before starting services
  - insert_local_fusionauth_variables rewritten: covers all 9 auth-related vars (was 4), replaces in-place instead of appending duplicates
  - NOTIFICATION_INGRESS_QUEUE needs to be added to both sops files (missing since email digest feature)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
