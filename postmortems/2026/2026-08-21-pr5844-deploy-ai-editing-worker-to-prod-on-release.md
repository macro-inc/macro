---
pr: 5844
title: "fix(ci): deploy ai-editing-worker to prod on release"
date: 2026-08-21
area: "ci"
crates: []
paths:
  - ".github/workflows/deploy_ai_editing_worker.yml"
  - ".github/workflows/release-production.yml"
  - "91943120-232d-4af7-91db-8be2ec0b0498.jsonl"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_ai_editing_worker.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/mod.rs"
severity: ci
source: enriched
---

# fix(ci): deploy ai-editing-worker to prod on release

[#5844](https://github.com/macro-inc/macro/pull/5844), merged 2026-08-21.

## Symptom

The AI editing worker was not deployed to production as part of the release workflow.

## Root cause

`deploy_ai_editing_worker.yml` did not expose a reusable workflow entry point for the release job.

## Fix

The worker workflow adds `workflow_call` with the deployment environment and Cloudflare secret. The release flow can invoke it for production, and manual dispatch retains explicit environment choices.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
