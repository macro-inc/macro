---
pr: 14051
title: "fix(teammate-work-log): leave out a link with an unknown entity type, not the page"
date: 2026-12-05
area: "teammate-work-log"
crates:
  - "teammate_work_log"
  - "model-entity"
  - "macro_db_client"
paths:
  - "crates/macro_db_client/migrations/20261205120000_teammate_work_log_entity_type_check.sql"
  - "crates/macro_db_client/migrations/20261205120001_teammate_work_log_entity_type_check_validate.sql"
  - "crates/model-entity/src/lib.rs"
  - "crates/teammate_work_log/AGENTS.md"
  - "crates/teammate_work_log/src/outbound/pg_work_log.rs"
  - "crates/teammate_work_log/src/outbound/pg_work_log/test.rs"
  - "postmortems/2026/2026-12-05-pr14051-leave-out-a-link-with-an-unknown-entity-type-not-the-page.md"
severity: user-facing
source: written
---

# fix(teammate-work-log): leave out a link with an unknown entity type, not the page

[#14051](https://github.com/macro-inc/macro/pull/14051), merged 2026-12-05.

## Symptom

One `teammate_work_log_entity` row with an `entity_type` the running build could not parse would fail every page of that teammate's Activity tab with a 500.

## Root cause

`PgWorkLog::page` parsed each link's stored text with `EntityType::from_str` and returned the first failure as `sqlx::Error::Decode` for the whole page. The column had no CHECK, so nothing kept stray values out, and a build older than the writer (rolling deploy) cannot read a newly added type.

## Fix

Links are read one at a time; an unparseable one is skipped with a structured `warn!` (table, log id, value). A CHECK (added `NOT VALID`, validated separately) limits the column to `EntityType`'s stored spellings.

## How it was found

Code reading during an audit of string-typed database states.

## Prevention

`a_link_may_name_every_entity_type` writes a link of every `EntityType` variant (new `EnumIter` derive) through the CHECK, so a new variant fails CI until the CHECK is widened; `a_stored_link_of_an_unknown_entity_type_is_left_out_not_the_page` covers the skip.

## Prior art

- [#9726](https://github.com/macro-inc/macro/pull/9726): skip and retire malformed connection rows on read, the same per-row skip.
- [#3426](https://github.com/macro-inc/macro/pull/3426): skip rows with unknown file types in the documents backfill.
- [#12488](https://github.com/macro-inc/macro/pull/12488): a skipped record gets a `warn!`, never a silent drop.
