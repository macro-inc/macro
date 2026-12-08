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
source: enriched
---

# fix(cursor): stop Cloud install daemons so the bake can exit

[#5812](https://github.com/macro-inc/macro/pull/5812), merged 2026-08-21.

## Symptom

The cloud install reported that the stack was ready but stayed open until its 90-minute cap.

## Root cause

`.cursor/install.sh` left Docker, Nix, and standalone database containers running after baking the snapshot. The installer waited for its process tree to exit.

## Fix

The install script stops the containers and daemons after the snapshot. `.cursor/cloud-lib.sh` also starts the daemons with a forked session so they can be managed separately.

## How it was found

The install log reported the durable stack ready, followed by the install timeout.

## Prevention

No new regression test added.

## Prior art

None found.
