---
pr: 1179
title: "fix(crm): stop telling teammates about archived people when a company is made private"
date: 2026-12-12
area: "crm"
crates:
  - "docs"
  - "crm_core"
  - "crm_outbound"
paths:
  - ".sqlx/query-257461fa84dabc14125115fedd869f6f54f99f2770718b44c55dbdec465bf4b2.json"
  - ".sqlx/query-63b2b6eedf3d58baa671f6542ff069f903c84e96315961ab9341b9b8a28bb9cf.json"
  - "crates/databases/crm/core/src/record_visibility.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/visibility_change.rs"
  - "crates/databases/crm/outbound/src/record_visibility/company_people.sql"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): stop telling teammates about archived people when a company is made private

[#1179](https://github.com/macro-inc/macro-internal/pull/1179).

## Symptom

When an owner made a company private, or shared it back, every member who saw the company received realtime notices naming the company's people, including people archived on their own at the company. Plain members never saw those people. They saw nothing on screen, but their devices received the ids of people only admins could see.

## Root cause

A company's visibility change tells its viewers about its Team people, with the company's viewers standing for theirs. The page query that lists those people (#968) took every Team person at the company, archived or not. It left out people private on their own, whom those viewers never saw, but not people archived on their own at a company that isn't archived. Archive and deletion (#1166) already leave those out; the visibility path never got the same rule.

## Fix

The page query leaves out a Team person archived on their own unless the company is archived too. It reads the company's archive state once per page and keeps its keyset scan on the `(company_id, id)` index. People archived along with an archived company are still told, since its viewers are admins who saw them.

## How it was found

Review of the #1166 change, which applied this rule to archive and deletion and noted that the make-private path still sent the ids.

## Prevention

The repository test for the page query now puts a person archived on their own next to visible people. It checks that the person is left out while the company is active, and listed once the company is archived. It failed before the fix.

## Prior art

- [#968](https://github.com/macro-inc/macro-internal/pull/968): added this query to tell former viewers about a private company's people; it left out private people but kept archived ones.
- [#1166](https://github.com/macro-inc/macro-internal/pull/1166): leaves Team people archived on their own out of archive and deletion notices (`ct.hidden AND NOT co.hidden`); this applies the same rule to visibility changes.
- [#553](https://github.com/macro-inc/macro-internal/pull/553): archive reads a record's viewers before the write so the right people are told.
