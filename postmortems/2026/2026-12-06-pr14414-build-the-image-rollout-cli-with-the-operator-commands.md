---
pr: 14414
title: "fix(ci): build the image roll-out CLI with the operator commands"
date: 2026-12-06
area: "ci"
crates:
  - xtask_workflows
paths:
  - ".github/workflows/firecracker-image-rollout.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/firecracker_image_rollout.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/firecracker_image_rollout/test.rs"
severity: ci
source: written
---

## Symptom

The Firecracker image rollout built and published an image, then its roll-out
job failed on the first CLI call: `error: unexpected argument '--env' found`.
No image could be made desired through the workflow.

## Root cause

The roll-out job builds `teammates_admin` with `--no-default-features` (to
leave out `mail`'s Kafka library) but names no feature, so the binary had only
`guest`: `--env` and `images` live behind `operator`. The agent runtime
rollout sets `CLI_FEATURE=operator`; the image rollout did not.

## Fix

The image rollout's CLI build sets `CLI_FEATURE=operator`, as the runtime
rollout's does.

## How it was found

The first dev rollout through the new path (image `macro-box-agent/2026-12-06d`)
failed at `images publish`; that rollout was finished by hand with a CLI built
with `operator`.

## Prevention

A test renders the workflow and checks the CLI build step enables `operator`.

## Prior art

None found: the roll-out job's CLI calls were added with the control-plane
image path (#13997) and had not run before.
