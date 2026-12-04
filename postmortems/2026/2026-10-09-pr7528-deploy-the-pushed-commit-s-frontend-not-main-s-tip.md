---
pr: 7528
title: "fix(ci): deploy the pushed commit's frontend, not main's tip"
date: 2026-10-09
area: "ci"
crates: []
paths:
  - ".github/workflows/deploy_web_app.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_web_app.rs"
severity: ci
source: backfilled
---

# fix(ci): deploy the pushed commit's frontend, not main's tip

[#7528](https://github.com/macro-inc/macro/pull/7528), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`deploy_web_app.yml` checked out `ref: ${{ github.ref_name }}`, i.e. whatever `main` pointed at when the web job started, while the backend jobs check out the pushed commit. A merge that lands while an earlier Deploy on Push run is still deploying its backend gets its frontend shipped against the older backend.

That's what broke agent sessions on dev on 2026-10-05: run 37367756135 deployed 6e0ad170's backend, then its web job (started 20:30) built `main` = a6de90d8 (#7206, merged 20:27). The new frontend queried `user.agentSession`, which dev's backend didn't serve yet, so sessions failed to load.

It happened again on 2026-10-08: run 37848827425 was for d3e3eda9e and deployed d3e3eda9e's backend, but its web job started at 22:27Z, after #7802 (speeds + Sol) merged at 22:16Z, and shipped #7802's frontend at 22:32Z (the dev bundle `app-CxuS_TJK.js` contains `gpt-6.1-sol`). Dev's frontend then offered fast mode and Sol against a harness that didn't support them ("The selected model no longer supports this speed"). The job log shows `git checkout --progress --force -B main refs/remotes/origin/main`.

Pin the checkout to `github.sha`. Deploy on Push is the only caller; under `workflow_call` that's the pushed commit. A manual `workflow_dispatch` gets the selected ref's head, which is what it got before.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
