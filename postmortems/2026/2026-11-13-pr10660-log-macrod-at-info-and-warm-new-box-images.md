---
pr: 10660
title: "fix(macro-box): log macrod at info and warm new box images"
date: 2026-11-13
area: "macro-box"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/src/telemetry.rs"
  - "nix/macro-box/AGENTS.md"
severity: user-facing
source: backfilled
---

# fix(macro-box): log macrod at info and warm new box images

[#10660](https://github.com/macro-inc/macro/pull/10660), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

- Inside a Macro computer, `macrod service` (and `macrod enroll`) flooded the guest journal with `hyper_util`/`hickory`/`mio`/`reqwest` TRACE lines. `telemetry::install` added a stderr fmt layer to the registry with no filter, so every crate logged at TRACE.
- The first computer created from a freshly imported image waited about 30s longer than later ones, because Incus (ZFS pool) unpacks the image into a cached volume the first time it is used.

## Fix

- `crates/coding_agent_worker/src/telemetry.rs`: the stderr layer now gets an `EnvFilter` from `RUST_LOG`, defaulting to `info`, the same default as the TUI log buffer. I fixed this in the shared binary rather than adding `RUST_LOG` to the box's systemd unit. Laptop `macrod service`/`enroll` used the same unfiltered layer and also logged dependencies at TRACE, so a unit-only override would have left laptops broken. `RUST_LOG` still overrides it, and the OTLP layer keeps its own span-name filter.
- `nix/macro-box/AGENTS.md`: after `incus image import`, the import runbook now runs `incus init` and then `incus delete` on a throwaway VM from the new alias. It uses the `macro-box` profile, the `default` pool and `migration.stateful=false`, matching what the fleet sets. The VM is created with `init`, never `launch`, so it never boots or enrolls.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
