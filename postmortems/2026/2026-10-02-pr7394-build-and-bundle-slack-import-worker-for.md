---
pr: 7394
title: "fix(nix): build and bundle Slack import worker for deployment"
date: 2026-10-02
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: enriched
---

# fix(nix): build and bundle Slack import worker for deployment

[#7394](https://github.com/macro-inc/macro/pull/7394), merged 2026-10-02.

## Symptom

The document storage deployment failed because Docker could not find the import worker binary in its prebuilt inputs.

## Root cause

The shared Pulumi stack needed two executables, but the document-storage Nix deploy artifact contained only the service binary.

## Fix

`nix/cloud-storage.nix` builds the worker in its own derivation and bundles both executables into the shared deploy artifact. The standalone worker stays opt-in for local builds.

## How it was found

The deployment reported that the prebuilt worker binary was missing.

## Prevention

`nix/cloud-storage.nix` checks every binary listed for the bundle in `.github/services-config.json` for executability before deployment.

## Prior art

None found.
