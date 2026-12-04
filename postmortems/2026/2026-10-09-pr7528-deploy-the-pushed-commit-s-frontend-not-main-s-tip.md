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
source: enriched
---

# fix(ci): deploy the pushed commit's frontend, not main's tip

[#7528](https://github.com/macro-inc/macro/pull/7528), merged 2026-10-09.

## Symptom

A deployment could ship a newer frontend against an older backend, causing agent sessions to fail to load.

## Root cause

`deploy_web_app.yml` checked out `github.ref_name`, which followed the branch tip when the web job started. Backend jobs used the triggering commit.

## Fix

Check out `github.sha` in the web workflow and its generator in `tooling/xtask/crates/xtask_workflows/src/workflows/deploy_web_app.rs`. Both sides of the deployment now build the pushed commit.

## How it was found

The PR body compares deployment logs and commit timing for two dev runs that shipped mismatched revisions.

## Prevention

No new regression test added.

## Prior art

None found.
