---
pr: 13344
title: "fix(convert): give each conversion its own LibreOffice profile"
date: 2026-12-03
area: "convert"
crates:
  - "convert_service"
paths:
  - "Cargo.lock"
  - "services/convert_service/AGENTS.md"
  - "services/convert_service/Cargo.toml"
  - "services/convert_service/src/process/convert.rs"
  - "services/convert_service/src/process/mod.rs"
  - "services/convert_service/src/process/test.rs"
  - "services/convert_service/src/process/wait_sites.rs"
severity: user-facing
source: enriched
---

# fix(convert): give each conversion its own LibreOffice profile

[#13344](https://github.com/macro-inc/macro/pull/13344), merged 2026-12-03.

## Symptom

Some Word conversions crashed during startup, and conversions that timed out did not report where the child had stopped.

## Root cause

Concurrent LibreOfficeKit children initialized the same default profile, and the conversion process logged little between startup and timeout.

## Fix

Set `UserInstallation` per conversion child inside its existing job folder. In `process/convert.rs`, time conversion phases and collect child thread wait sites before a timeout kill.

## How it was found

Concurrent conversions on the service runtime image reproduced startup crashes with the shared profile.

## Prevention

Add concurrent conversion, profile cleanup, URL and timeout diagnostics coverage in `services/convert_service/src/process/test.rs`.

## Prior art

None found.
