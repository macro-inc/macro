---
pr: 8659
title: "fix(deps): update tokio and ctutils past RUSTSEC-2026-0385 and -0386"
date: 2026-10-23
area: "deps"
crates: []
paths:
  - "Cargo.lock"
severity: user-facing
source: backfilled
---

# fix(deps): update tokio and ctutils past RUSTSEC-2026-0385 and -0386

[#8659](https://github.com/macro-inc/macro/pull/8659), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

cargo-deny fails on every open pull request (for example #8645 and #8647) since two advisories were published today: RUSTSEC-2026-0385 (non-constant-time mask generation in `ctutils` 0.4.2) and RUSTSEC-2026-0386 (`tokio` `AsyncFd` constructors violate I/O safety in 1.52.3).

## Fix

- `cargo update -p tokio -p ctutils`: tokio 1.52.3 → 1.54.1, ctutils 0.4.2 → 0.4.5. Lockfile only.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
