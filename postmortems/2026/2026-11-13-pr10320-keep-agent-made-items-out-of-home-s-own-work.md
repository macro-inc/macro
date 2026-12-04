---
pr: 10320
title: "fix(work-feed): keep agent-made items out of Home's own work"
date: 2026-11-13
area: "work-feed"
crates:
  - "bot_id"
  - "soup"
paths:
  - "Cargo.lock"
  - "crates/bot_id/src/lib.rs"
  - "crates/soup/Cargo.toml"
  - "crates/soup/src/outbound/pg_soup_repo/attention.rs"
  - "docs/agent-guide/home.md"
severity: user-facing
source: enriched
---

# fix(work-feed): keep agent-made items out of Home's own work

[#10320](https://github.com/macro-inc/macro/pull/10320), merged 2026-11-13.

## Symptom

An agent-created task or document appeared in the user's Home work feed, and an agent edit could move an existing item to the top.

## Root cause

The Home attention query counted activity by subject alone. Agent actions could name the user as subject while a bot was the actor.

## Fix

`crates/soup/src/outbound/pg_soup_repo/attention.rs` excludes agent-attributed writes from the user's own-work recency. It uses the stored bot principal prefix from `bot_id`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
