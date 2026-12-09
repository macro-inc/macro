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
source: enriched
---

# fix(macro-box): log macrod at info and warm new box images

[#10660](https://github.com/macro-inc/macro/pull/10660), merged 2026-11-13.

## Symptom

The local agent daemon flooded the guest journal with dependency trace logs. The first VM from a freshly imported image started more slowly than later VMs.

## Root cause

The stderr layer in `telemetry::install` lacked a filter. Incus unpacked the new image into a cached volume on first use.

## Fix

`telemetry.rs` filters stderr with `RUST_LOG` and defaults to info. `nix/macro-box/AGENTS.md` documents preparing the image cache after import.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
