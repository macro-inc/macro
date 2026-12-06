---
pr: 13353
title: "fix(convert): load documents in batch mode so damaged ones fail fast"
date: 2026-12-03
area: "convert"
crates:
  - "convert_service"
paths:
  - "Cargo.lock"
  - "nix-support/root-cargo-output-hashes.nix"
  - "services/convert_service/AGENTS.md"
  - "services/convert_service/Cargo.toml"
  - "services/convert_service/src/process/convert.rs"
  - "services/convert_service/src/process/test.rs"
severity: user-facing
source: enriched
---

# fix(convert): load documents in batch mode so damaged ones fail fast

[#13353](https://github.com/macro-inc/macro/pull/13353), merged 2026-12-03.

## Symptom

Some damaged Word files stayed pending as conversion retries hung until their worker deadlines.

## Root cause

LibreOffice's normal document load could open a repair dialog in an unattended child. No one dismissed it, so the process waited until killed.

## Fix

`process/convert.rs` uses the new load-with-options binding and sets batch mode. LibreOffice cancels the dialog and the conversion reports the damaged package immediately.

## How it was found

On the service image, five damaged files timed out before the fix and failed in about 0.6 seconds with it.

## Prevention

`services/convert_service/src/process/test.rs` updates conversion coverage.

## Prior art

None found.
