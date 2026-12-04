---
pr: 5812
title: "fix(cursor): stop Cloud install daemons so the bake can exit"
date: 2026-08-21
area: "cursor"
crates: []
paths:
  - ".cursor/cloud-lib.sh"
  - ".cursor/install.sh"
  - "CLAUDE.md"
severity: user-facing
source: backfilled
---

# fix(cursor): stop Cloud install daemons so the bake can exit

[#5812](https://github.com/macro-inc/macro/pull/5812), merged 2026-08-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Build `bld-20260821-35d35f14` printed `cursor-cloud install: durable stack ready` at 10:02 (17 minutes in) and then never exited. Cursor waited until the 90-minute install cap.
- The bake itself is fine: S3 substitution, aux images, and the init snapshot all completed. What stayed running is `dockerd`, `nix-daemon`, and the `just run_dbs -d` Postgres/Redis containers. `just stack down` does not stop those databases (different compose file). Cursor treats leftover servers as part of the install process tree.
- Stop containers and daemons after the snapshot bake. Images, volumes, and the Nix store stay on disk; `start.sh` / `infra.sh` bring the processes back.
- Launch `dockerd` and `nix-daemon` with `setsid --fork` so `sudo` does not leave a waiter inherited by `exec nix develop`.

## How it was found

_not recorded_

## Prevention

- [ ] Merge and retrigger the Cursor Cloud environment build
- [ ] Confirm logs show `durable stack ready` and then an `[INSTALL] Exit code: 0` well under 90 minutes
- [ ] Confirm a session can still `bash .cursor/infra.sh` and `bash .cursor/stack.sh`

## Prior art

_not recorded_
