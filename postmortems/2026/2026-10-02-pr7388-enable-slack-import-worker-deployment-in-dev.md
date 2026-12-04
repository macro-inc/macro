---
pr: 7388
title: "fix(infra): enable Slack import worker deployment in dev"
date: 2026-10-02
area: "infra"
crates: []
paths:
  - "infra/stacks/cloud-storage-service/Pulumi.dev.yaml"
severity: internal
source: backfilled
---

# fix(infra): enable Slack import worker deployment in dev

[#7388](https://github.com/macro-inc/macro/pull/7388), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Set `cloud-storage-service:deploy_slack_import_worker: true` in the dev stack only.
- Leave production and the runtime `SLACK_IMPORT_ENABLED` intake flag unchanged.

## How it was found

_not recorded_

## Prevention

- Parsed YAML and verified the dev flag is boolean true.
- Verified production is unchanged and the PR modifies only `Pulumi.dev.yaml`.
- `just check` attempted, but its Git-based change detection cannot inspect this jj workspace; no checks ran.

## Prior art

_not recorded_
