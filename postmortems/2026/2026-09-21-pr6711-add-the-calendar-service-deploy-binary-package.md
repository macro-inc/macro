---
pr: 6711
title: "fix(nix): add the calendar-service deploy binary package"
date: 2026-09-21
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: enriched
---

# fix(nix): add the calendar-service deploy binary package

[#6711](https://github.com/macro-inc/macro/pull/6711), merged 2026-09-21.

## Symptom

The deploy-on-push calendar-service build failed to evaluate its Nix package, which
caused the shared migrate and deploy jobs to be skipped.

## Root cause

The matrix included calendar-service without a matching Nix entry in
`deployServiceBinaryDefinitions`.

## Fix

`nix/cloud-storage.nix` adds the calendar-service definition with the `calendar_service`
package and binary. The matrix can now resolve the requested build derivation.

## How it was found

The calendar-service matrix job failed while evaluating
`deploy-service-binaries-calendar-service`.

## Prevention

No new regression test added.

## Prior art

- [#6623](https://github.com/macro-inc/macro/pull/6623): Adds calendar-service to the deploy build matrix.
