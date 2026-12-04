---
pr: 11457
title: "fix(deps): bump lettre, libz-sys, cookie, url and postgres-protocol"
date: 2026-11-27
area: "deps"
crates: []
paths:
  - "Cargo.lock"
  - "deny.toml"
severity: user-facing
source: backfilled
---

# fix(deps): bump lettre, libz-sys, cookie, url and postgres-protocol

[#11457](https://github.com/macro-inc/macro/pull/11457), merged 2026-11-27.

## Symptom

_not recorded_

## Root cause

The daily `cargo deny check advisories` run on `main` has failed every day since at least 2026-11-22 ([latest run](https://github.com/macro-inc/macro/actions/runs/45952956955)). It reports these errors:

- lettre 0.11.22: RUSTSEC-2026-0560 through 0565. These cover STARTTLS response injection, SMTP command injection through missing dot-stuffing, a panic on an all-whitespace `EHLO` reply line, misdelivery with a quoted local part, a panic on a CR/LF display name, and unbounded reply buffering.
- libz-sys 1.1.31 (via flate2 and rdkafka-sys): it bundles a zlib with a heap buffer overflow (RUSTSEC-2026-0544).
- cookie 0.18.1: private cookie nonces can repeat in processes that fork (RUSTSEC-2026-0594).
- url 2.5.8: `Url::origin()` overflows the stack on nested `blob:` URLs (RUSTSEC-2026-0592).
- chrono 0.4.45: flagged unmaintained (RUSTSEC-2026-0543). No release fixes this.

It also warns about a duplicate ignore entry, six ignores that no longer match, and three yanked versions.

## Fix

- `Cargo.lock`: each crate the run flags as vulnerable moves to its patched release. lettre goes to 0.11.24 (with email-encoding 0.4.3), libz-sys to 1.1.33, cookie to 0.18.3, and url to 2.5.9 (with form_urlencoded 1.2.3).
- `Cargo.lock`: postgres-protocol moves from 0.6.11 to 0.6.12, which fixes RUSTSEC-2026-0179 and 0180. `deny.toml` ignored both, so those two ignores are removed.
- `Cargo.lock`: the yanked chacha20 0.10.0, clipboard-win 5.4.1 and crypto-bigint 0.7.6 move to their latest patch releases: 0.10.2, 5.4.3 and 0.7.11. crypto-bigint brings ctutils 0.4.8 and updates its references in elliptic-curve, primefield, rfc6979 and russh.
- The lockfile diff touches only those package entries and references. On the pinned toolchain, `cargo update -p` also reshuffles about a dozen unrelated dependency edges (windows-sys, socket2, base64, heck, getrandom). A no-op `cargo update -p lettre --precise 0.11.24` reshuffles the same edges, so this PR leaves them out. `cargo metadata --locked` accepts the lockfile as committed.
- `deny.toml`: ignore RUSTSEC-2026-0543. It reports that chrono is unmaintained, not that it is vulnerable. About half the workspace crates use chrono, and so do sqlx, async-graphql, oauth2 and schemars, so moving to jiff or time is a separate migration.
- `deny.toml`: remove the ignores that cargo-deny reports as not encountered:
  - RUSTSEC-2026-0098, 0099, 0104, 0346 and 0349: rustls 0.21 and rustls-webpki 0.101 are no longer locked.
  - RUSTSEC-2026-0381: the advisory now lists webpki-roots 0.26.11 as unaffected. The `[bans]` entries that reject every other vulnerable webpki-roots version stay.
- `deny.toml`: drop the duplicate RUSTSEC-2026-0441 entry and keep the more specific reason.
- `deny.toml`: correct the RUSTSEC-2026-0387 reason. crypto-bigint 0.5.5 has no patched release. It comes in through aws-sigv4's SigV4a signing, and also through elliptic-curve 0.13 (p256 and p384, for jsonwebtoken and aws-sigv4). No code signs JWTs with EC keys, so jsonwebtoken only verifies ECDSA signatures. SigV4a signing runs only for S3 multi-region access points and SES global endpoints, and no code uses either.

Two of the advisories barely touched this workspace:

- Only `ses_client`'s local SMTP (Mailpit) transport uses lettre. Dev and prod send through SES.
- No crate enables cookie's `private` feature, so the nonce path isn't compiled in.

The url bump does matter: code calls `Url::origin()` on URLs it doesn't control, for example attachment URIs.

With this branch, `cargo deny check advisories` passes with no errors or warnings.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
