---
pr: 9219
title: "fix(granola): delete hosted connector connections with their user"
date: 2026-10-30
area: "granola"
crates:
  - "fixtures"
  - "macro_db_client"
  - "src"
paths: []
severity: user-facing
source: "written"
---

# fix(granola): delete hosted connector connections with their user

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#9219](https://github.com/macro-inc/macro/pull/9219), merged 2026-10-30.

## Symptom

Connector sync reconciliation repeatedly failed in production for connections whose users had been deleted.

## Root cause

The retired hosted connection table had no user foreign key, so enabled orphan connections were picked up for sync and failed a downstream user foreign key.

## Fix

The user-cascade migration dated 2026-10-30 removes orphan connections and adds a cascading foreign key for user updates and deletes. The connection rows now follow the user lifecycle.

## How it was found

Production reconciliation logged the sync connection foreign-key violation on repeated ticks.

## Prevention

The retired connector’s `test.rs` covers user deletion, rename, and rejection of a connection without a user.

## Prior art

None found.
