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
source: enriched
---

# fix(openbao): offer only the dev stack in deploy-openbao

[#12710](https://github.com/macro-inc/macro/pull/12710), merged 2026-12-01.

## Symptom

OpenBao's manual production workflow always failed because the selected stack did not exist.

## Root cause

The workflow generator offered `prod` even though the application stack only had development configuration.

## Fix

Limit dispatch to `dev` in `deploy_openbao.rs` and the generated workflow. Extend the always-run cleanup to remove Docker registry credentials as well as AWS profiles.

## How it was found

_not recorded_

## Prevention

`xtask_workflows/src/workflows/deploy_openbao/test.rs` checks the supported stack and cleanup step.

## Prior art

None found.
