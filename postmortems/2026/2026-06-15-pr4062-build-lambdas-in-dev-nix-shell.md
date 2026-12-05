---
pr: 4062
title: "fix(nix): build lambdas in dev nix shell"
date: 2026-06-15
area: "nix"
crates: []
paths:
  - "flake.nix"
severity: user-facing
source: enriched
---

# fix(nix): build lambdas in dev nix shell

[#4062](https://github.com/macro-inc/macro/pull/4062), merged 2026-06-15.

## Symptom

Local Lambda builds in the Nix dev shell could fail while compiling the TLS dependency.

## Root cause

The default `aws-lc-sys` compiler path rejected the Zig compiler wrapper used by the
Lambda build.

## Fix

`flake.nix` adds Zig, cargo-zigbuild, CMake, and NASM to the dev shell. It selects the
CMake builder for `aws-lc-sys` to match the Lambda derivations.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
