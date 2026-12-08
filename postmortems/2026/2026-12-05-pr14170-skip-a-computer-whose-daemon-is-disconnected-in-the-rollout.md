---
pr: 14170
title: "fix(hosted_runtimes): skip a computer whose daemon is disconnected in the rollout"
date: 2026-12-05
area: "teammates"
crates:
  - "hosted_runtimes"
paths:
  - "crates/hosted_runtimes/src/domain/release_rollout.rs"
  - "crates/hosted_runtimes/src/outbound/pg/release_channels.rs"
severity: internal
source: written
---

# fix(hosted_runtimes): skip a computer whose daemon is disconnected in the rollout

[#14170](https://github.com/macro-inc/macro/pull/14170), merged 2026-12-05.

## Symptom

On dev, a release rollout queued updates to two running agent computers
whose guest daemons were disconnected (an older protocol the harness
refuses). The updates sat unsettled until their deadline, and while they did
the computers could not be released.

## Root cause

The rollout took any running, awake computer as updatable. It never looked
at whether the computer's daemon was connected, so an update went to a
computer that could not receive it.

## Fix

A running, awake computer whose daemon is not connected sits the pass out:
nothing starts on it and it counts toward nothing (`daemon_disconnected` on
the pass's span), unless the rollout's own update is already in flight on it.
The channel's idle check leaves such a computer out too.

## How it was found

Stuck rollout updates on dev blocking the release of two old agent computers.

## Prevention

Rollout tests of a disconnected computer and of a daemon dropping mid-update;
a pg test of the connected read and the idle check.
