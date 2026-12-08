---
pr: 7817
title: "fix(web): keep a deploy from deleting a running build's chunks"
date: 2026-10-09
area: "web"
crates:
  - "web"
paths:
  - "apps/web/scripts/retain-recent-builds.sh"
  - "apps/web/scripts/retain-recent-builds.test.ts"
  - "apps/web/src/lib/core/agent-fold/client.test.ts"
  - "apps/web/src/lib/core/agent-fold/client.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.test.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.ts"
  - "apps/web/src/lib/core/agent-session/load-telemetry.ts"
  - "infra/stacks/web-app/index.ts"
severity: user-facing
source: enriched
---

# fix(web): keep a deploy from deleting a running build's chunks

[#7817](https://github.com/macro-inc/macro/pull/7817), merged 2026-10-09.

## Symptom

An open agent session tab could report a fold worker failure after a deployment because the worker script returned 404.

## Root cause

The deploy's asset sync deleted files absent from the new build, even when still referenced by tabs on the previous build.

## Fix

`retain-recent-builds.sh` retains assets referenced by recent builds before pruning unused files. The worker client and session telemetry distinguish script load failures from processing failures.

## How it was found

Chrome testing distinguished script 404s from worker startup exceptions and reported processing errors.

## Prevention

`apps/web/scripts/retain-recent-builds.test.ts` tests asset retention. The agent fold client and session tests cover the distinct worker failure path.

## Prior art

None found.
