---
pr: 14152
title: "fix(ci): roll a runtime out on the environment it was dispatched for"
date: 2026-12-05
area: "ci"
crates:
  - "xtask_workflows"
paths:
  - ".github/workflows/agent-runtime-rollout.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/agent_runtime_rollout.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/agent_runtime_rollout/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/agent_runtime_rollout_run.sh"
severity: ci
source: written
---

# fix(ci): roll a runtime out on the environment it was dispatched for

[#14152](https://github.com/macro-inc/macro/pull/14152), merged 2026-12-05.

## Symptom

None seen yet: a prod dispatch of the Agent runtime rollout would have read
prod's operator key and sent it to dev's harness, which refuses it.

## Root cause

#14064 made `teammates_admin` take `--env` and, in the roll-out script, passed
the literal `--env dev`, written when the workflow was still dev-only; #13972
had since made it accept `dev` or `prod`.

## Fix

The script passes `--env "$ENVIRONMENT"`, the dispatched environment it
already reads the Doppler config by.

## How it was found

Code reading while adapting the image rollout to `--env`.

## Prevention

`agent_runtime_rollout/test.rs` runs the roll-out step against stand-ins for
dev and prod and checks the environment and key the CLI gets; it fails on the
previous script.

## Prior art

None found.
