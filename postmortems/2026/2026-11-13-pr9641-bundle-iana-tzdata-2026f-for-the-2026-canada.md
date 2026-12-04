---
pr: 9641
title: "fix(time-zones): bundle IANA tzdata 2026f for the 2026 Canada changes"
date: 2026-11-13
area: "time-zones"
crates:
  - "activity"
  - "email"
  - "email_api_client"
  - "scheduled_action"
paths:
  - ".gitattributes"
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/activity/src/outbound/pg_activity_repo.rs"
  - "crates/activity/src/outbound/pg_activity_repo/test.rs"
  - "crates/email/src/domain/calendar_invitation_parser/test.rs"
  - "crates/email/src/domain/calendar_invitation_parser/windows_zones.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/calendar/test.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/zones.rs"
  - "crates/scheduled_action/src/domain/event_trigger/test.rs"
  - "docs/development/rust.md"
  - "nix/cloud-storage.nix"
  - "vendor/chrono-tz/Cargo.lock"
  - "vendor/chrono-tz/Cargo.toml"
  - "vendor/chrono-tz/LICENSE"
  - "vendor/chrono-tz/README-MACRO.md"
  - "vendor/chrono-tz/README.md"
  - "vendor/chrono-tz/build.rs"
  - "vendor/chrono-tz/src/binary_search.rs"
  - "vendor/chrono-tz/src/lib.rs"
  - "vendor/chrono-tz/src/prebuilt/directory.rs"
  - "vendor/chrono-tz/src/prebuilt/mod.rs"
  - "vendor/chrono-tz/src/prebuilt/timezones.rs"
  - "vendor/chrono-tz/src/serde.rs"
  - "vendor/chrono-tz/src/timezone_impl.rs"
  - "vendor/chrono-tz/tests/codegen.rs"
  - "vendor/chrono-tz/tests/numberphile.rs"
  - "vendor/chrono-tz/tests/tzfile.rs"
  - "vendor/chrono-tz/tz/LICENSE"
  - "vendor/chrono-tz/tz/NEWS"
  - "vendor/chrono-tz/tz/africa"
  - "vendor/chrono-tz/tz/antarctica"
  - "vendor/chrono-tz/tz/asia"
  - "vendor/chrono-tz/tz/australasia"
  - "vendor/chrono-tz/tz/backward"
  - "vendor/chrono-tz/tz/etcetera"
  - "vendor/chrono-tz/tz/europe"
  - "vendor/chrono-tz/tz/northamerica"
  - "vendor/chrono-tz/tz/southamerica"
  - "vendor/chrono-tz/update-tzdata.sh"
severity: user-facing
source: enriched
---

# fix(time-zones): bundle IANA tzdata 2026f for the 2026 Canada changes

[#9641](https://github.com/macro-inc/macro/pull/9641), merged 2026-11-13.

## Symptom

Rust services could compute times an hour off in affected Canadian zones, and Outlook calendar reads or writes could place events at the wrong time.

## Root cause

The workspace used `chrono-tz` data from 2025b, which lacked the 2026 time-zone changes.

## Fix

`Cargo.toml` points to the vendored `chrono-tz` with IANA data 2026f. The changed callers and fixtures use the revised transition dates.

## How it was found

_not recorded_

## Prevention

`crates/email_api_client/src/outbound/outlook/calendar/test.rs` updates calendar conversion coverage, and `crates/activity/src/outbound/pg_activity_repo/test.rs` updates repeated-midnight cases.

## Prior art

None found.
