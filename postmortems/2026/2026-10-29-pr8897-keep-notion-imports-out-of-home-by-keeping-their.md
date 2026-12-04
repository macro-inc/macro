---
pr: 8897
title: "fix(import): keep Notion imports out of Home by keeping their Notion dates"
date: 2026-10-29
area: "import"
crates:
  - "ai_tools"
  - "import"
paths:
  - "crates/ai_tools/AGENTS.md"
  - "crates/ai_tools/src/import_trackers.rs"
  - "crates/ai_tools/src/import_workspace.rs"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/import/AGENTS.md"
  - "crates/import/src/domain/ports.rs"
  - "crates/import/src/domain/service/notion_workspace/object.rs"
  - "crates/import/src/domain/service/notion_workspace/write.rs"
  - "crates/import/src/domain/service/notion_workspace/write/database.rs"
  - "crates/import/src/domain/service/notion_workspace/write/database/test.rs"
  - "crates/import/src/domain/service/workspace/run/test.rs"
severity: user-facing
source: enriched
---

# fix(import): keep Notion imports out of Home by keeping their Notion dates

[#8897](https://github.com/macro-inc/macro/pull/8897), merged 2026-10-29.

## Symptom

A workspace import could fill Home's recent section with old pages, tasks, and folders.

## Root cause

The importer created every object with the import time, which satisfied Home's recent update filter.

## Fix

The workspace importer passes `SourceDates` when creating documents and tasks. Dated folders derive their time range from their imported descendants.

## How it was found

_not recorded_

## Prevention

`import/src/domain/service/workspace/run/test.rs` and `notion_workspace/write/database/test.rs` cover preserving source dates.

## Prior art

- [#8923](https://github.com/macro-inc/macro/pull/8923): Added creation with source dates for documents and folders.
