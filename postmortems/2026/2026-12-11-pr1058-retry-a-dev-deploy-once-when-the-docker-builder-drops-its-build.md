---
pr: 1058
title: "fix(ci): retry a dev deploy once when the Docker builder drops its build"
date: 2026-12-11
area: "ci"
crates:
  - "xtask_workflows"
paths:
  - ".github/actions/deploy-cloud-storage-pulumi/action.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/composite/deploy_cloud_storage_pulumi.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/composite/deploy_cloud_storage_pulumi/pulumi_up.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/composite/cloud_storage_pulumi.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/composite/cloud_storage_pulumi/test.rs"
  - "postmortems/2026/2026-12-11-pr1058-retry-a-dev-deploy-once-when-the-docker-builder-drops-its-build.md"
severity: internal
source: written
---

# fix(ci): retry a dev deploy once when the Docker builder drops its build

[#1058](https://github.com/macro-inc/macro-internal/pull/1058).

## Symptom

A dev deploy on push failed its `Deploy email-service` and `Deploy event-stream-service` jobs. Both failed inside `pulumi up` on a `docker-build:index:Image` resource, 25 seconds apart: one with `failed to receive status: rpc error: code = NotFound desc = no such job`, the other with `DeadlineExceeded: context deadline exceeded`. Dev kept running the previous images until the next deploy.

## Root cause

Image builds run on a shared Namespace remote BuildKit builder, which occasionally loses an in-flight build. The deploy action ran `pulumi up` once through `pulumi/actions`, so a single dropped build failed the whole deploy. Nothing in the services, their stacks or their handoff artifacts was wrong: the same images had built on the previous four dev deploys, and the other 12 services in the run deployed.

## Fix

The deploy action installs Pulumi with `pulumi/actions` and runs `pulumi up` from `pulumi_up.sh`. When the first attempt fails and its log shows a `docker-build` image failing on a BuildKit transport error (`rpc error: code = NotFound/Unavailable/Canceled/DeadlineExceeded`, `context deadline exceeded`, connection reset, unexpected EOF), it runs `pulumi up` once more. Every other failure, such as a Dockerfile step exiting non-zero or an ECS rollout failing, fails at once, as before.

## How it was found

Reading the failed jobs' logs and comparing them with the earlier dev deploys of the same services.

## Prevention

The retry itself. The `xtask_workflows` test that checks every Pulumi step carries `GITHUB_TOKEN` now also covers the script step.

## Prior art

None found.
