---
pr: 5807
title: "fix(nix): pin agent-client-protocol rust-sdk output hash"
date: 2026-08-21
area: "nix"
crates: []
paths:
  - "nix-support/root-cargo-output-hashes.nix"
severity: user-facing
source: backfilled
---

# fix(nix): pin agent-client-protocol rust-sdk output hash

[#5807](https://github.com/macro-inc/macro/pull/5807), merged 2026-08-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- `agent-client-protocol` is a Cargo git dep (`8769d16`) but was missing from `nix-support/root-cargo-output-hashes.nix`.
- Evaluating `.#local-stack-binaries` therefore cloned via host `git-remote-https`. On Cursor Cloud that binary is poisoned by the flake's `LD_LIBRARY_PATH` (Nix glibc 2.42 vs Ubuntu libc), so install failed before S3 substitution could run.
- Pin the fetch hash so eval does not need git. Verified `nix eval .#packages.x86_64-linux.local-stack-binaries.drvPath` succeeds.

## How it was found

_not recorded_

## Prevention

- [x] `nix-prefetch-git` of rev `8769d16` → `sha256-QI/EyiWoZtIDdbMcMXVcFji/LK0Za4k4aP/4Ho1cx1g=`
- [x] `nix eval` of `local-stack-binaries` on this tree no longer warns about a missing output hash
- [ ] After merge, retrigger the Cursor environment Build; install should get past `local-stack-binaries` and copy from `s3://macro-nix-cache`

## Prior art

_not recorded_
