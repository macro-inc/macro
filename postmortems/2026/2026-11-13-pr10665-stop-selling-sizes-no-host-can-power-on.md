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
source: backfilled
---

# fix(computers): stop selling sizes no host can power on

[#10665](https://github.com/macro-inc/macro/pull/10665), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Computer sizes cost 1 (Standard), 2 (Large) and 4 (XL) units. A host's sold capacity is its awake capacity times the oversell factor, and reserve only checked sold headroom. A host with 3 awake and 9 sold units therefore offered and sold an XL that could never be powered on on any host.

## Fix

- `reserve` only picks hosts whose `awake_capacity_units` fit the size; otherwise the purchase fails as `SoldOut` (409) before billing.
- `offers` is computed from `ComputerRepo::allocation`: a size no host can run awake is left out of the list rather than shown as sold out, since waiting would never make it available. The remaining sizes report `soldOut` per host (a host must both run the size and have sold headroom). `HostAllocation` gains `runs` / `sells`; the `sold_out_sizes` port and its query are removed. The API shape is unchanged.
- The Buy dialog's size picker shows "No computer sizes are available right now." when no size is offered.
- Docs: capacity in `docs/architecture/macro-computers.md`, the Buy step in the settings agent guide.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/computers/components/computer-size-picker.test.tsx`

## Prior art

_not recorded_
