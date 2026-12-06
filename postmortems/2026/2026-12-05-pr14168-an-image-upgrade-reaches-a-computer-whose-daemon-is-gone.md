---
pr: 14168
title: "fix(hosted_runtimes): an image upgrade reaches a computer whose daemon is gone"
date: 2026-12-05
area: "hosted_runtimes"
crates:
  - "hosted_runtimes"
paths:
  - "crates/hosted_runtimes/src/domain/operator/image_upgrade.rs"
  - "crates/hosted_runtimes/src/domain/operator/test/image_upgrade.rs"
  - "docs/runbooks/agent-teammates-prod.md"
severity: internal
source: written
---

# fix(hosted_runtimes): an image upgrade reaches a computer whose daemon is gone

[#14168](https://github.com/macro-inc/macro/pull/14168), merged 2026-12-05.

## Symptom

On dev, after the guest protocol bump (#14165) deployed, the image upgrade meant
to replace the refused daemons finished "done" with both agent computers
skipped: "in use until the idle deadline". The agents stayed offline.

## Root cause

The upgrade's busy check counted `!daemon_connected` as in use, so a computer
whose daemon the harness refused could never be upgraded, though the upgrade is
what replaces that daemon.

## Fix

The busy check keeps the image hold and the harness's in-use signal (turns,
open screens) and drops the daemon condition; the reconnect check after the
boot still verifies the new daemon.

## How it was found

The dev rollout of the protocol-2 image (run 47542035346).

## Prevention

A test that a computer whose daemon is gone is upgraded while one in use waits;
the prod runbook's protocol-bump trap describes the order and the idle wait.

## Prior art

- #14165 bumped the guest protocol, which made every agent daemon disconnected
  at once and exposed this.
