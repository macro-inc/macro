---
pr: 6476
title: "fix(lgtm): lgtm stack SELinux error"
date: 2026-09-16
area: "lgtm"
crates: []
paths:
  - "docker/docker-compose.yml"
severity: user-facing
source: enriched
---

# fix(lgtm): lgtm stack SELinux error

[#6476](https://github.com/macro-inc/macro/pull/6476), merged 2026-09-16.

## Symptom

The local LGTM stack could encounter SELinux access errors when reading the Tempo configuration.

## Root cause

The Tempo bind mount in `docker-compose.yml` specified `ro` without a relabel flag.

## Fix

The mount now uses `ro,Z`. This preserves read-only access and relabels the file for the container.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
