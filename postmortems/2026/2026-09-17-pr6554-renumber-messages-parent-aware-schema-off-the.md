---
pr: 6554
title: "fix(db): renumber messages_parent_aware_schema off the duplicated migration version"
date: 2026-09-17
area: "db"
crates:
  - "macro_db_client"
paths:
  - "crates/macro_db_client/migrations/20260917175816_messages_parent_aware_schema.sql"
severity: user-facing
source: backfilled
---

# fix(db): renumber messages_parent_aware_schema off the duplicated migration version

[#6554](https://github.com/macro-inc/macro/pull/6554), merged 2026-09-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`20260910144348` was used by two migrations that both merged to `main`: `add_claude_oauth_grants` (#6465) and `messages_parent_aware_schema` (#6423). sqlx keys migrations by that integer version, so a fresh `sqlx migrate run` dies with a duplicate `_sqlx_migrations_pkey`, and on dev the oauth one won (it sorts first alphabetically) while the messages migration was silently skipped and never applied.

This renames the messages migration forward to `20260917175816`, leaving the oauth migration on `20260910144348` where dev already recorded it. The messages schema has not been applied to any environment, so re-versioning it is safe and it simply applies fresh on the next migrate. Verified a clean end-to-end `sqlx migrate run` on a scratch database. The rest of the channel/comment messages stack (nullable columns, mapping FKs) is renumbered to follow it in its own PRs.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
