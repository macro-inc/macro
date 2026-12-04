---
pr: 10157
title: "fix(macrod): stop the control panel's memory from growing"
date: 2026-11-10
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/Cargo.toml"
  - "crates/coding_agent_worker/e2e/memory_soak.py"
  - "crates/coding_agent_worker/src/main.rs"
  - "crates/coding_agent_worker/src/tui/api.rs"
  - "crates/coding_agent_worker/src/tui/api/test.rs"
  - "crates/coding_agent_worker/src/tui/app.rs"
severity: user-facing
source: backfilled
---

# fix(macrod): stop the control panel's memory from growing

[#10157](https://github.com/macro-inc/macro/pull/10157), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

The `macrod` control panel's resident memory grew without bound: about 2–4 MB a
minute per process, reaching 9–10 GB after a few days, and back to about 30 MB
after a restart. Its `macrod herdr-acp` children stayed small.

It is not a leak; the live heap stays flat. Under heaptrack, a glibc build of the
same code peaked at 2.95 MB of live heap over 16 minutes, and its RSS stayed flat
too. The growth comes from the Linux release's allocator plus a lot of churn:

- The Linux release is linked by `cargo zigbuild`. zig 0.16's libc `malloc` is
  `std.heap.SmpAllocator` (`lib/c/malloc.zig`):
  - It never unmaps small-allocation slabs.
  - It puts each freed block on the **freeing** thread's list.
  - Before mapping a new slab, it checks only the allocating thread's list and
    one other.

  Tokio drops a value on whichever worker held it last, so memory allocated on
  one thread and freed on another is effectively never reused.
- The panel re-reads the dashboard every 3 s and built a new `reqwest::Client`
  for each read. Building a client loads and parses the system root certificates:
  about 3,200 allocations per refresh, 90% of them in `rustls-native-certs`. The
  client is built on the panel's thread and released on workers, so every refresh
  left its certificate store behind.

Measured on musl release builds:

| build | dashboard soak (`e2e/memory_soak.py`, 12 min) | relay workload (5 sessions replaying 4.6 MB per reconnect) |
| --- | --- | --- |
| `main` | +25.3 MB after warm-up | ~6.5 MB/min, linear |
| shared client only | +3.5 MB after warm-up | ~1 MB/min |
| shared client + mimalloc | +0.0 MB after warm-up | rises to 53 MB, then drops back to 46 MB |

A minimal program using the same `reqwest` features, built the same way, shows the
mechanism. With a new client and three GETs per iteration, RSS goes 4.8 → 220 MB
over 1,000 iterations while a counting allocator reports 271 KB live throughout.
It stays flat on glibc, on a current-thread runtime, and with mimalloc.

## Fix

```
before: refresh (panel thread) ── Client::new() ── parse ~150 roots ──┐
        worker drops last ref ── free → worker's freelist ────────────┤ never reused
        next refresh ── panel thread's list empty → map new slabs ◄───┘

after:  one Client for the panel's lifetime; mimalloc returns blocks
        freed on any thread to the page they came from
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
