---
pr: 6476
title: "fix(lgtm): lgtm stack SELinux error"
date: 2026-09-16
area: "lgtm"
crates: []
paths:
  - "docker/docker-compose.yml"
severity: user-facing
source: backfilled
---

# fix(lgtm): lgtm stack SELinux error

[#6476](https://github.com/macro-inc/macro/pull/6476), merged 2026-09-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

SELinux (like fedora) gives frequent errors when running the lgtm grafana stack due to missing the Z on the file modifier

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
