---
pr: 5806
title: "fix(cloud): call nix via NIX_BIN after develop replaces PATH"
date: 2026-08-21
area: "cloud"
crates: []
paths:
  - ".cursor/cloud-lib.sh"
severity: user-facing
source: backfilled
---

# fix(cloud): call nix via NIX_BIN after develop replaces PATH

[#5806](https://github.com/macro-inc/macro/pull/5806), merged 2026-08-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- `install.sh` re-enters the flake with `nix develop --command`, which replaces `PATH` with the shell packages. The host `nix` CLI is not one of them.
- `build_local_stack_binaries` was the only caller that used a bare `nix`, so the first post-merge bake died at `cloud-lib.sh:243` after cargo/bun caches were already warm.
- Use the same `NIX_BIN` (`/nix/var/nix/profiles/default/bin/nix`) every other helper already uses.

## How it was found

_not recorded_

## Prevention

- [x] Confirmed this is the only bare `nix` invocation in `.cursor/`
- [ ] Retrigger the Cursor environment Build on `main` after merge; install log should show `nix build .#local-stack-binaries` substituting from S3 instead of `command not found`

## Prior art

_not recorded_
