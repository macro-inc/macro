---
pr: 12710
title: "fix(openbao): offer only the dev stack in deploy-openbao"
date: 2026-12-01
area: "openbao"
crates: []
paths:
  - ".github/workflows/deploy-openbao.yml"
  - "infra/stacks/openbao-ci/index.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_openbao.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_openbao/test.rs"
severity: internal
source: backfilled
---

# fix(openbao): offer only the dev stack in deploy-openbao

[#12710](https://github.com/macro-inc/macro/pull/12710), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

`deploy-openbao` offered `env: prod`, but `infra/stacks/openbao` accepts only its dev stack and has no `Pulumi.prod.yaml`, so every prod preview or up failed. The always() cleanup also removed only the AWS profiles, and a comment in `openbao-ci` still described chained sessions, which nothing uses since each account gets its own GitHub OIDC session.

## Fix

- `deploy_openbao.rs`: the `env` choice is `dev` only, with a comment saying where `prod` goes back once its stack exists. The prod OIDC roles in `infra/stacks/openbao-ci` stay as they are.
- The always() cleanup step, renamed "Remove the credentials", also deletes `~/.docker/config.json` so no registry login outlives the job.
- Tests cover the single choice and the Docker config removal; `deploy-openbao.yml` regenerated.
- `openbao-ci/index.ts`: the session-duration comment no longer mentions role chaining.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
