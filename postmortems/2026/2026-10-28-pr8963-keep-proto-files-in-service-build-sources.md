---
pr: 8963
title: "fix(nix): keep .proto files in service build sources"
date: 2026-10-28
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: backfilled
---

# fix(nix): keep .proto files in service build sources

[#8963](https://github.com/macro-inc/macro/pull/8963), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

The first dev deploy of whatsapp-session-service failed: the Nix source
filter drops `.proto` files, so the `whatsmeow_signal` (and
`whatsmeow_proto`) build scripts can't find the protobuf files they
compile.

## Fix

Add `proto` to the asset filter in `nix/cloud-storage.nix`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
