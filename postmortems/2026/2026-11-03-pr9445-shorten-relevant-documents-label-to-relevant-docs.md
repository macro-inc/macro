---
pr: 9445
title: "fix(tasks): shorten Relevant Documents label to Relevant Docs"
date: 2026-11-03
area: "tasks"
crates:
  - "docs"
  - "macro_db_client"
  - "system_properties"
paths:
  - "apps/docs/concepts/properties.mdx"
  - "crates/macro_db_client/migrations/20261103174124_rename_relevant_documents_to_relevant_docs.sql"
  - "crates/system_properties/src/domain/model/constants/system_property_key.rs"
severity: user-facing
source: backfilled
---

# fix(tasks): shorten Relevant Documents label to Relevant Docs

[#9445](https://github.com/macro-inc/macro/pull/9445), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

"Relevant Documents" was wider than the task side panel's label column, so its Add button sat out of line with Depends On and Subtasks. A migration renames the system property to "Relevant Docs", which fits the column; the Rust constant and the properties doc match it.

Macro agent session: https://macro.com/app/agent/af2157d5-cb87-5455-9ea0-9602875bf895

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
