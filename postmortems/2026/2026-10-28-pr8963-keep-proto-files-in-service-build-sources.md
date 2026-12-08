---
pr: 8963
title: "fix(nix): keep .proto files in service build sources"
date: 2026-10-28
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: enriched
---

# fix(nix): keep .proto files in service build sources

[#8963](https://github.com/macro-inc/macro/pull/8963), merged 2026-10-28.

## Symptom

The first development deployment of the WhatsApp session service failed to build because
protobuf inputs were missing.

## Root cause

The Nix source filter excluded `.proto` files required by the `whatsmeow_signal` and
`whatsmeow_proto` build scripts.

## Fix

`nix/cloud-storage.nix` adds protobuf files to the asset filter. The service build
receives the files its build scripts compile.

## How it was found

The development deploy failed in the service's first build.

## Prevention

No new regression test added.

## Prior art

None found.
