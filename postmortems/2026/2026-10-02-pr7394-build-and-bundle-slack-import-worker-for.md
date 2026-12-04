---
pr: 7394
title: "fix(nix): build and bundle Slack import worker for deployment"
date: 2026-10-02
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: backfilled
---

# fix(nix): build and bundle Slack import worker for deployment

[#7394](https://github.com/macro-inc/macro/pull/7394), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Fix the document-storage deployment failure: Docker could not find `/prebuilt/slack_import_worker`.
- Add a separate worker Nix derivation, including its pruned workspace dependency closure and shared dependency warmup.
- Bundle both binaries into `deploy-service-binaries-document-storage-service`, the artifact CI already builds for the shared Pulumi stack.
- Validate executable artifacts against `services-config.json` during bundle creation, before Pulumi runs.
- Preserve the worker’s opt-in status for default local-stack builds. No Pulumi flags or production configuration changes.

## How it was found

_not recorded_

## Prevention

- Nix parse, locked-flake derivation evaluation, and `nixfmt --check` passed using Nix in Docker.
- Verified worker build/warmup commands and all 101 worker source-closure members in the evaluated derivations.
- Verified default local-stack inputs exclude the worker and use the unbundled DSS build.
- Exercised the evaluated bundle script with fixtures: both binaries copied successfully; missing and non-executable workers were rejected.
- `just check` attempted; Git-based change detection cannot inspect the non-colocated jj workspace, so it ran no checks.
- Full Rust release build and deployment not run.

## Prior art

_not recorded_
