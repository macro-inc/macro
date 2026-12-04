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
source: enriched
---

# fix(tasks): shorten Relevant Documents label to Relevant Docs

[#9445](https://github.com/macro-inc/macro/pull/9445), merged 2026-11-03.

## Symptom

The task side panel's Add button for Relevant Documents did not align with the neighboring property controls.

## Root cause

The system property's display name exceeded the available label column.

## Fix

Rename the property to Relevant Docs in `20261103174124_rename_relevant_documents_to_relevant_docs.sql`. Update `system_property_key.rs` and the properties documentation to match.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
