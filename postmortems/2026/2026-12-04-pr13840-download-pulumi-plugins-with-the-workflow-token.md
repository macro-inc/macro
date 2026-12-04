---
pr: 13840
title: "fix(ci): download Pulumi provider plugins with the workflow token"
date: 2026-12-04
area: "ci"
crates:
  - "xtask_workflows"
paths:
  - ".github/actions/deploy-cloud-storage-pulumi/action.yml"
  - ".github/actions/preview-cloud-storage-pulumi/action.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/composite/cloud_storage_pulumi.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/composite/cloud_storage_pulumi/test.rs"
severity: ci
source: written
---

# fix(ci): download Pulumi provider plugins with the workflow token

[#13840](https://github.com/macro-inc/macro/pull/13840), merged _not yet_.

## Symptom

Deploy on Push's "Deploy agent-harness-service" job failed on dev five times
between 2026-11-30 and 2026-12-04, while every other service deployed. The
error was `Could not automatically download and install resource plugin
'pulumi-resource-doppler' at version v0.9.0 ... rate limit exceeded: 403`.

## Root cause

The agent-harness-service stack is the only Deploy on Push stack that uses
the Doppler provider (`@pulumiverse/doppler`). Pulumi downloads that plugin
from GitHub releases (`github://api.github.com/pulumiverse`). The `pulumi up`
step in `deploy-cloud-storage-pulumi` ran without `GITHUB_TOKEN`, so the
download was anonymous. GitHub allows 60 anonymous API calls an hour per IP,
and Namespace runners share IPs. Whenever the `/pulumi/plugins` cache missed
(the cache step continues on error), the download could hit that limit and
the stack failed.

## Fix

The shared `pulumi_step` sets `GITHUB_TOKEN: ${{ github.token }}` for both
the deploy and preview actions. Pulumi authenticates plugin downloads with
it, which raises the limit to the repository's token budget.

## How it was found

Reading the failed Deploy on Push runs from the last days with
`gh run list` and `gh run view --log`.

## Prevention

`cloud_storage_pulumi/test.rs` fails if a `pulumi/actions` step in either
action lacks the token.

## Prior art

None found. #9761 passes a GitHub token to the preview workflow, but only
for the Nix cache.
