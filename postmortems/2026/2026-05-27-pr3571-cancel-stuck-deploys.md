---
pr: 3571
title: "fix(ci): cancel stuck deploys"
date: 2026-05-27
area: "ci"
crates: []
paths:
  - ".github/workflows/cancel-stuck-cloud-storage-deploys.yml"
severity: ci
source: enriched
---

# fix(ci): cancel stuck deploys

[#3571](https://github.com/macro-inc/macro/pull/3571), merged 2026-05-27.

## Symptom

Stuck cloud storage deployment workflows could remain active for three hours before meeting the cancellation threshold.

## Root cause

`cancel-stuck-cloud-storage-deploys.yml` used 180 minutes for both the workflow input default and environment fallback.

## Fix

Lower both defaults to 90 minutes. Scheduled and default manual runs now use the same shorter cutoff.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
