---
pr: 7302
title: "fix(local): relabel FusionAuth kickstart mount for SELinux"
date: 2026-10-01
area: "local"
crates: []
paths:
  - "docs/RUNNING_LOCALLY.md"
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose.rs"
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose/test.rs"
severity: internal
source: enriched
---

# fix(local): relabel FusionAuth kickstart mount for SELinux

[#7302](https://github.com/macro-inc/macro/pull/7302), merged 2026-10-01.

## Symptom

The local launcher could wait for an application that the auth container had never provisioned, even though the container reported healthy.

## Root cause

The generated FusionAuth kickstart mount was read-only and had no SELinux relabel option. The auth process could not read the mounted file.

## Fix

The local Compose generator uses `:ro,Z` for the dedicated kickstart bind mount. The local-development guide describes recovery using the existing instance volumes.

## How it was found

An SELinux runtime reproduction returned `Permission denied` for the original mount.

## Prevention

`tooling/xtask/crates/xtask_local/src/local/gen_compose/test.rs` checks the mount for default and named instances.

## Prior art

None found.
