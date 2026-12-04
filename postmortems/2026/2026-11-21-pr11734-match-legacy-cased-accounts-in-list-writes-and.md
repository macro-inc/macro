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
source: enriched
---

# fix(contacts): match legacy-cased accounts in list writes and deletion checks

[#11734](https://github.com/macro-inc/macro/pull/11734), merged 2026-11-21.

## Symptom

Interactions could skip older accounts, and contact list cleanup could classify those accounts as deleted.

## Root cause

The list SQL matched canonical lowercase IDs to the stored user ID exactly, missing legacy IDs containing uppercase characters.

## Fix

Match accounts by ID or canonical email in the interaction insert, missing-profile check, and deletion guard. Share the legacy lookup in `legacy_user.sql`.

## How it was found

_not recorded_

## Prevention

The contacts repository tests cover canonical interaction writes and profile recognition for legacy cased accounts.

## Prior art

None found.
