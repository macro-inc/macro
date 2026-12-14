---
pr: 1442
title: "fix(ci): download Pulumi plugins with the workflow token when applying platform stacks"
date: 2026-12-14
area: "ci"
crates:
  - "xtask_workflows"
paths:
  - ".github/workflows/deploy_all_services.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_all_services.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/deploy_all_services/test.rs"
severity: ci
source: written
---

# fix(ci): download Pulumi plugins with the workflow token when applying platform stacks

[#1442](https://github.com/macro-inc/macro-internal/pull/1442).

## Symptom

The dev deploy failed in Deploy Cloud Storage Services' "Apply platform
stacks" job. The log was mostly Node SDK gRPC noise (`failed to deliver log
message`, `Channel has been shut down`, `14 UNAVAILABLE`); the first error was
`Could not automatically download and install resource plugin
'pulumi-resource-doppler' at version v0.9.0 ... rate limit exceeded: 403`.

## Root cause

The `doppler-projects` stack uses the Doppler provider, which Pulumi downloads
from pulumiverse's GitHub releases through the GitHub API. The "Apply
doppler-projects and internal-pki" step ran without `GITHUB_TOKEN`, so when the
`/pulumi/plugins` cache lacked the plugin the download was anonymous and hit
the 60/hour per-IP limit shared across Namespace runners. #13840 fixed the
same thing for the per-service Pulumi actions, but this job is a separate
script step and was not covered.

## Fix

The step sets `GITHUB_TOKEN: ${{ github.token }}`, so plugin downloads are
authenticated.

## How it was found

Reading the failed run's log with `gh run view --log` and finding the first
error before the gRPC noise.

## Prevention

`deploy_all_services/test.rs` fails if any step in the deploy workflow whose
script runs pulumi lacks the token.

## Prior art

- #13840 (`postmortems/2026/2026-12-04-pr13840-download-pulumi-plugins-with-the-workflow-token.md`):
  same 403 on the Doppler plugin in the per-service deploy action; fixed there
  only, which is why this job still failed.
