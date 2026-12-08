---
pr: 4566
title: "fix: curl in flake"
date: 2026-07-07
area: "repo"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: enriched
---

# fix: curl in flake

[#4566](https://github.com/macro-inc/macro/pull/4566), merged 2026-07-07.

## Symptom

The bundled librdkafka build required curl headers even with `WITH_CURL=0`.

## Root cause

librdkafka 2.12 defined `WITH_OAUTHBEARER_OIDC` to zero or one. `rdkafka_conf.c` used `#ifdef`, which included the curl header even at zero.

## Fix

`nix/cloud-storage.nix` adds `curl.dev` to the build libraries. It supplies headers for C compilation without adding a libcurl link.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4560](https://github.com/macro-inc/macro/pull/4560): Switched the build to statically linked Kafka.
