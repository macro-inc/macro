---
pr: 11704
title: "fix(contacts): read address-book names through the viewer's mailboxes"
date: 2026-11-20
area: "contacts"
crates:
  - "macro_db_client"
paths:
  - ".sqlx/query-039cee00e19f73d0699d04933834137f83b5eae4755d35e04355a43e780295a9.json"
  - ".sqlx/query-f380bb436b98b88fcea7f017a0677f3cfd1df62693d899f49174c8c4063d574e.json"
  - "crates/macro_db_client/AGENTS.md"
  - "crates/macro_db_client/src/user/get_user_name.rs"
  - "crates/macro_db_client/src/user/get_user_name/names_with_email.sql"
  - "crates/macro_db_client/src/user/get_user_name/tests.rs"
severity: user-facing
source: backfilled
---

# fix(contacts): read address-book names through the viewer's mailboxes

[#11704](https://github.com/macro-inc/macro/pull/11704), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

The contact directory fills in a display name for every contact it returns, up to 500 per statement, and falls back to the viewer's own address book for people without a profile name. The statement joined `email_links` inside its per-contact subquery and filtered it by the viewer there. That left the planner two ways to find one address-book row: through the viewer's mailboxes, or by searching every mailbox's contacts for the address and discarding the rows that are not the viewer's. Which one it chose depended on what the `email_links` statistics say about the viewer.

With statistics that overestimate the viewer's share of mailboxes, a custom plan took the second way: one trigram index search per requested contact, about 250,000 buffer hits and 2 to 3 seconds for a batch of 500, against about 3 ms through the viewer's mailboxes. A people search runs this statement once per page it scans, up to four times a request, and a change to people search in tabs without a local cache (#11705) is about to send more of those requests. This removes the slow plan before that change lands, so it should deploy first.

## Fix

The viewer's mailboxes are read once per statement into an array, and each contact's address-book name is an index probe on `(link_id, email_address)` for those mailboxes. The viewer no longer appears inside the per-contact subquery, so no estimate about them can change its plan. This is the shape the contact paging query already uses for its viewer.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/macro_db_client/src/user/get_user_name/tests.rs`

## Prior art

_not recorded_
