---
pr: 14161
title: "fix(hosted_runtimes): skip a computer whose guest runs a runtime command in the rollout"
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

# fix(hosted_runtimes): skip a computer whose guest runs a runtime command in the rollout

[#14161](https://github.com/macro-inc/macro/pull/14161), merged 2026-12-05.

## Symptom

On dev, two new agent computers each got a release rollout update to the
release their guest was installing at that moment; the guest refused both.
A computer refused that way stayed due for a retry although it ran the
release.

## Root cause

The rollout saw a computer with no recorded release and started an update,
not knowing its guest was mid-install: the install records the release only
when it finishes. And a computer's standing followed its last attempt before
what it runs, so a refusal outranked the recorded release.

## Fix

The rollout leaves out a computer whose guest has a runtime command in
flight (unless it is the rollout's own update), and a computer that runs the
release is done whatever its last try said.

## How it was found

The refused updates on dev right after the guest daemon cut-over's first
installs.

## Prevention

Rollout tests of the install race and of a refusal on a computer already on
the release; a pg test of the busy read.
