---
pr: 6351
title: "fix(dockerfile): support podman for agent harness container"
date: 2026-09-11
area: "dockerfile"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/container/Dockerfile"
severity: user-facing
source: enriched
---

# fix(dockerfile): support podman for agent harness container

[#6351](https://github.com/macro-inc/macro/pull/6351), merged 2026-09-11.

## Symptom

Building the agent-harness container with Podman could fail during base-image lookup.

## Root cause

`crates/agent_harness/container/Dockerfile` used unqualified image names and invoked Podman's short-name resolution.

## Fix

The Dockerfile qualifies its Rust and Ubuntu images with the Docker Hub registry and namespace. Podman can resolve the declared sources directly.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
