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
source: backfilled
---

# fix(import): keep Notion imports out of Home by keeping their Notion dates

[#8897](https://github.com/macro-inc/macro/pull/8897), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

A Notion import fills the Home sidebar: every imported page, row body, task and folder shows under "Last few minutes". Home's Signal tab lists documents and folders updated in the last two weeks, sorted by `updatedAt`, and the importer created every object at import time.

## Fix

Stacked on #8923, which lets documents and folders be created with their source's dates. Each object is created with its Notion dates, so nothing has to be backdated afterwards.

```
folder (Notion root, page folders, bodies/tasks folders)
  └─ create_project_dated_by_contents → starts never edited, parent untouched
page / row body / task
  └─ create with Notion created + last_edited
       └─ its folder and every folder above it widen to those dates
```

Old pages fall out of Home. Pages edited in Notion recently still show, under their real dates. Editing a doc in Macro bumps it as usual. A page whose Notion metadata can't be read keeps its import time.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
