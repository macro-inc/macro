---
pr: 11734
title: "fix(contacts): match legacy-cased accounts in list writes and deletion checks"
date: 2026-11-21
area: "contacts"
crates:
  - "contacts"
paths:
  - ".sqlx/query-21031b20bf303e906efc6bd49aa21e17dfdd6c87f77c95a062549b692a96d0a9.json"
  - ".sqlx/query-3d654b638d78212e496d2e7bf27ae8a18049c7068edcceb8d7f830fcfc990ad4.json"
  - ".sqlx/query-4d171d1b63402d47eab958cb0a79ce7601edc628dc2df555f0275ee252a08291.json"
  - ".sqlx/query-7c2a5d4ce432770318c2810eff807d5adb25163c99501ff78884636c3d6dc42d.json"
  - ".sqlx/query-8c73ceaebdf844c974f4a45892e9db5fa417ff48002236860930a7a3a542446c.json"
  - "crates/contacts/AGENTS.md"
  - "crates/contacts/src/outbound/repository/lists.rs"
  - "crates/contacts/src/outbound/repository/lists/fixtures/legacy_user.sql"
  - "crates/contacts/src/outbound/repository/lists/missing_profiles.sql"
  - "crates/contacts/src/outbound/repository/lists/record_interactions.sql"
  - "crates/contacts/src/outbound/repository/lists/test.rs"
severity: user-facing
source: backfilled
---

# fix(contacts): match legacy-cased accounts in list writes and deletion checks

[#11734](https://github.com/macro-inc/macro/pull/11734), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

The list-aware contacts writes check that every id names a Macro account,
but they compared the canonical (lowercase) id with `"User".id` exactly.
Some older accounts have a `"User".id` stored with capitals, so:

- `record_interactions.sql` skipped them: they never got `interacted`
  rows, live or in the backfill.
- `missing_profiles.sql` reported them as deleted, so if one reached
  `drop_deleted_accounts` its lists would be dropped, inbox rows included.
- The `delete_user_lists` guard did not see their profile, so it would
  delete their rows while the account still existed.

This must ship before `contacts-list-writes` is turned on.
Task: https://macro.com/app/task/01a1fbca-f50c-7ef3-a460-815d11e9ad0e

## Fix

- All three checks match a profile by id or by `lower(email) =
  substr(id, 7)` (`User_lower_email_idx`), the same match the backfill's
  orphan sweep uses. Rows still name the canonical input id, which is what
  the directory reads.
- `record_interactions.sql` materializes the user and peer lists, so each
  id is checked once. With the `OR`, the planner otherwise re-ran the peer
  checks for every user (4,000 probes instead of 500).
- The `EXISTS` subqueries carry `OFFSET 0`. Without it, when `"User"`
  statistics are stale, Postgres hashed the whole table for these checks;
  that happens on main too (2.6 s for the insert, 47 s for
  `missing_profiles` with a generic plan).
- DB tests: an interaction with a legacy-cased account lists it and
  notifies both sides; `missing_profiles` does not report it; deleting its
  lists is refused until the profile is gone, then succeeds. All three
  fail on main.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
