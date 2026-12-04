---
pr: 11840
title: "fix(connectors): hand overlaid apps that refuse Macro's client back to Pipedream"
date: 2026-11-22
area: "connectors"
crates:
  - "connectors"
  - "macro_db_client"
paths:
  - "crates/connectors/src/outbound/overlays/test.rs"
  - "crates/macro_db_client/migrations/20261122192418_overlays_that_refuse_registration.sql"
severity: user-facing
source: backfilled
---

# fix(connectors): hand overlaid apps that refuse Macro's client back to Pipedream

[#11840](https://github.com/macro-inc/macro/pull/11840), merged 2026-11-22.

## Symptom

_not recorded_

## Root cause

Figma can't be connected (connect answers 500) and existing Pipedream Figma connections stopped counting, because Figma is overlaid onto a server that refuses Macro's client; 70 other overlaid apps refuse it the same way.

## Fix

A forward migration deletes those 71 rows from `mcp_overlays`, which hands each app back to Pipedream for new connections and makes existing Pipedream connections count again (the overlay catalog's 5-minute cache picks it up; no code change). A regression test checks the migrated table overlays none of them.

## How it was found

_not recorded_

## Prevention

- `cargo test -p connectors --lib` (249 passed) against a fresh local MacroDB, including the new `apps_that_refuse_macro_are_not_overlaid`; `cargo fmt --check` clean.
- Database review: one `DELETE ... WHERE app_slug IN (...)` on `mcp_overlays`, a reference table of under 500 rows keyed by `app_slug`; it deletes 71 rows by primary key in one short transaction. Nothing references the table by foreign key, and deployed code reads it through a cache and treats a missing row as "served by Pipedream", so it is compatible with the running services. No applied migration was edited.
- Not verified: signing in to Figma (or any of these apps) through Pipedream on dev, because the dev Pipedream project is in development mode and needs a Pipedream project member's login. A user who completed a native sign-in to one of these servers before its vendor started refusing would now see that row as a server added by URL; that couldn't be checked without production data, and it can only exist where a vendor changed its policy after the seed.

## Prior art

_not recorded_
