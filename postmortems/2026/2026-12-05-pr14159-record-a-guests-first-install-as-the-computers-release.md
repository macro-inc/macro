---
pr: 14159
title: "fix(hosted_runtimes): record a guest's first install as the computer's release"
date: 2026-12-05
area: "teammates"
crates:
  - "hosted_runtimes"
  - "agent_harness_service"
paths:
  - "services/agent_harness_service/src/computers/guest.rs"
  - "crates/hosted_runtimes/src/outbound/pg.rs"
severity: internal
source: written
---

# fix(hosted_runtimes): record a guest's first install as the computer's release

[#14159](https://github.com/macro-inc/macro/pull/14159), merged 2026-12-05.

## Symptom

After the guest daemon cut-over, a computer whose guest installed its first
runtime still had no `runtime_version`, so the release rollout queued an
update to the release it already ran.

## Root cause

The first install (`runtime.install`) is sent by the harness's guest route,
outside the release rollout, and only the rollout's update outcome wrote
`runtime_version`. The rollout reads only that column.

## Fix

An applied first install records its release on the computer, only while the
computer records none.

## How it was found

Checking what the cut-over kept from an earlier first-install change that
recorded the release, which was closed as superseded.

## Prevention

A guest route test asserts that an applied install is recorded once and a
refused one is not.
