---
pr: 12460
title: "fix(deps): patch curve25519-dalek for RUSTSEC-2026-0620"
date: 2026-12-01
area: "deps"
crates: []
paths:
  - "Cargo.lock"
  - "deny.toml"
severity: user-facing
source: backfilled
---

# fix(deps): patch curve25519-dalek for RUSTSEC-2026-0620

[#12460](https://github.com/macro-inc/macro/pull/12460), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

The daily `cargo deny advisories` run on `main` fails on RUSTSEC-2026-0620:
curve25519-dalek's AVX-512 backend can return wrong scalar multiplication
results for an attacker-chosen point, in versions 1.1.0 through 5.0.0.
`Cargo.lock` has two copies, 5.0.0 and 4.1.3, and both are reported.

## Fix

- `Cargo.lock`: curve25519-dalek 5.0.0 → 5.1.0, the patched release. That
  copy comes in through ed25519-dalek 3, x25519-dalek 3, russh, ssh-key and
  libsignal-core. Only the curve25519-dalek entries change; `cargo update -p`
  also moved unrelated edges (heck, getrandom), which are left as they were.
- `deny.toml` `[advisories]`: ignore RUSTSEC-2026-0620, which now matches
  only 4.1.3.
  - 4.x has no patched release (4.2.0 is yanked; the fix is only in 5.1.0).
    4.1.3 comes in through ed25519-dalek 2, used by our jsonwebtoken 10.3 fork
    and by livekit-api 0.4's jsonwebtoken 10.4, and through x25519-dalek 2 in
    `whatsmeow`.
  - 4.0.0–4.1.3 compile the AVX-512 backend only under `cfg(nightly)`, which
    their `build.rs` sets only for a nightly rustc. CI and deploy builds of
    this lockfile use the pinned stable 1.94.0 (`rust-toolchain.toml`, the
    fenix toolchains in the default nix shells, stable Rust Docker images),
    and nothing sets `-C target-cpu`, AVX-512 target features or a
    `curve25519_dalek_backend` cfg, so they run the AVX2 or serial backend,
    which the advisory lists as unaffected. The one nightly toolchain is the
    local `tauri-android` dev shell; it builds the Tauri app, whose own
    lockfile has no curve25519-dalek, and the Android release workflows load
    the default shell.
- `deny.toml` `[bans]`: an ignore covers the advisory ID, not a version, so
  five `deny` entries reject every affected version outside 4.0.0–4.1.3,
  prereleases included (a semver range matches a prerelease only when one of
  its bounds names one). These run in the PR `cargo deny` job.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
