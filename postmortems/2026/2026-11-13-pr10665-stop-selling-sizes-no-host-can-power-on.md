---
pr: 10665
title: "fix(computers): stop selling sizes no host can power on"
date: 2026-11-13
area: "computers"
crates:
  - "hosted_runtimes"
  - "web"
paths:
  - ".sqlx/query-2d943f12b03de16e20b8872b0ab7f74ab3dc711b76796979427878f989ba6636.json"
  - ".sqlx/query-cf71836888145d7b6ea373cd4572fc402eb34f899e7b5260c4f37d044dba6325.json"
  - "apps/web/src/features/settings/computers/components/computer-size-picker.test.tsx"
  - "apps/web/src/features/settings/computers/components/computer-size-picker.tsx"
  - "apps/web/src/lib/i18n/locales/en/computers.ts"
  - "crates/hosted_runtimes/src/domain/fakes.rs"
  - "crates/hosted_runtimes/src/domain/models.rs"
  - "crates/hosted_runtimes/src/domain/ports.rs"
  - "crates/hosted_runtimes/src/domain/service.rs"
  - "crates/hosted_runtimes/src/domain/service/test/capacity.rs"
  - "crates/hosted_runtimes/src/domain/service/test/comped.rs"
  - "crates/hosted_runtimes/src/outbound/pg.rs"
  - "crates/hosted_runtimes/src/outbound/pg/reservations.rs"
  - "crates/hosted_runtimes/src/outbound/pg/test.rs"
  - "crates/hosted_runtimes/src/outbound/pg/test/capacity.rs"
  - "docs/agent-guide/settings.md"
  - "docs/architecture/macro-computers.md"
severity: user-facing
source: enriched
---

# fix(computers): stop selling sizes no host can power on

[#10665](https://github.com/macro-inc/macro/pull/10665), merged 2026-11-13.

## Symptom

A computer size could be sold even when no host could power it on.

## Root cause

Reservation checked sold capacity, including oversell, without requiring enough awake capacity on an individual host.

## Fix

The repository reserves only on a host that can run the requested size. The service omits sizes no host can run, and the picker shows an empty state when none are offered.

## How it was found

_not recorded_

## Prevention

`hosted_runtimes/src/domain/service/test/capacity.rs` covers runnable and sold-out offers, and `src/outbound/pg/test.rs` updates reservation coverage.

## Prior art

None found.
