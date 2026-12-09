---
pr: 5315
title: "fix(otel): set up otel in prod"
date: 2026-07-30
area: "otel"
crates: []
paths:
  - ".github/workflows/release-production.yml"
severity: ci
source: enriched
---

# fix(otel): set up otel in prod

[#5315](https://github.com/macro-inc/macro/pull/5315), merged 2026-07-30.

## Symptom

_not recorded_

## Root cause

The production web release workflow did not supply the OpenTelemetry exporter and
environment variables.

## Fix

`.github/workflows/release-production.yml` sets `VITE_OTEL_EXPORTER_URL` and
`VITE_OTEL_ENV` for the production web build. The build receives the production trace
endpoint and environment label.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
