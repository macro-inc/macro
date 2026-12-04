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
source: backfilled
---

# fix(time-zones): bundle IANA tzdata 2026f for the 2026 Canada changes

[#9641](https://github.com/macro-inc/macro/pull/9641), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Since 2026-11-01, local times that Macro's Rust services compute in British Columbia, Alberta, Manitoba and the Northwest Territories have been an hour off. `chrono-tz` 0.10.4 bundles IANA tzdata 2025b, and crates.io has nothing newer. IANA modelled the 2026 changes in releases 2026b through 2026f:

| Zone | 2025b, on 2026-11-02 | 2026f |
| --- | --- | --- |
| `America/Edmonton`, `America/Inuvik` | -07 (MST) | -06, year-round |
| `America/Vancouver` | -08 (PST) | -07, year-round |
| `America/Winnipeg` | -06 (CST) | -05, year-round |
| `America/Havana` | -05 | -04 until 2027-11-07 |

Every Rust path that resolves these zones was affected, and writes as well as reads. Outlook timed reads were an hour off and all-day events landed a day early. Outlook creates and moves landed an hour off for every attendee, because Macro sends Graph a local time computed with `chrono-tz` plus the zone name, and Graph applies current rules to it. Outlook series end dates, routine cron schedules, scheduling links, reminders, invitation parsing, `.ics` exports and the agent's current time were affected too.

## Fix

```
crates.io chrono-tz 0.10.4 ──vendored──▶ vendor/chrono-tz
  src/*.rs                                src/*.rs (unchanged)
  tz/ = IANA 2025b                        tz/ = IANA 2026f, comments stripped
  src/prebuilt/ (generated)               src/prebuilt/ regenerated from tz/
                                          update-tzdata.sh <release>
```

`[patch.crates-io]` points the workspace's only `chrono-tz` (which `rrule` also resolves to) at the vendored copy, so no caller changes. This follows `vendor/utoipa-swagger-ui`: the same patch entry, a `README-MACRO.md` listing what differs from the published crate, and `vendor/` excluded from the workspace so the copy's own tests and codegen never run in workspace builds. Deploy builds compile from pruned sources that stub every `[patch.crates-io]` crate they do not list, which would have shipped an empty `chrono-tz`. `nix/cloud-storage.nix` therefore lists `vendor/chrono-tz` next to `utoipa-swagger-ui`, and its `pruned-deploy-src-vendored-patches` check now fails when a deploy source lacks the tables.

`vendor/chrono-tz/update-tzdata.sh 2026f` downloads a release from data.iana.org, checks its signature against the tz maintainer's key, writes `tz/`, and regenerates `src/prebuilt/` with the crate's own codegen test. A future IANA release is that one command plus a commit with a test of the rule change.

The Rust code is byte-identical to the crates.io release; only the data differs. The prebuilt tables are generated ahead of time like the published crate's (7.08 MB against 7.26 MB), so build time and binary size do not change. The regenerated tables were compared with the output of `zic`, IANA's own compiler, for the signed 2026f release: every zone, hourly, from 1970 to 2037, with no difference.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `vendor/chrono-tz/tests/codegen.rs`
- `vendor/chrono-tz/tests/numberphile.rs`
- `vendor/chrono-tz/tests/tzfile.rs`

## Prior art

_not recorded_
