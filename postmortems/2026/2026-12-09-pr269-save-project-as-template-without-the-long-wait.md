---
pr: 269
title: "fix(project-templates): save project as template without the long wait"
date: 2026-12-09
area: "project-templates"
crates:
  - "web"
  - "project_templates_core"
  - "document_storage_service"
paths:
  - "Cargo.lock"
  - "apps/web/src/features/project-templates/queries/templates.ts"
  - "apps/web/src/features/projects/project-title-menu.tsx"
  - "apps/web/src/lib/i18n/locales/en/create.ts"
  - "crates/projects/templates/project_templates/core/Cargo.toml"
  - "crates/projects/templates/project_templates/core/src/capture.rs"
  - "crates/projects/templates/project_templates/core/src/capture/test.rs"
  - "docs/agent-guide/tasks.md"
  - "docs/guides/project-templates.md"
  - "services/document_storage_service/src/service/project_templates.rs"
  - "postmortems/2026/2026-12-09-pr269-save-project-as-template-without-the-long-wait.md"
severity: user-facing
source: written
---

# fix(project-templates): save project as template without the long wait

[#269](https://github.com/macro-inc/macro-internal/pull/269).

## Symptom

Choosing **Save project as template** closed the menu and showed nothing
until the template editor opened. In production the capture request took
3.1–5.7 s; projects with more open tasks waited longer.

## Root cause

`CaptureSource` in `document_storage_service` checked view access one task
at a time, once in `task_properties` and again in `task`, each a database
round trip. It then read each task's Markdown from the editing worker in
sequence, so the request grew linearly with the task count. The web client
also refetched the field catalog before sending the capture request, and
showed no progress while both ran.

## Fix

- Check task access in bulk (`generate_document_view_access_receipts`), one
  query for the property read and one for the body read, instead of two per
  task. A task the viewer can no longer see, or one deleted meanwhile, refuses
  the capture with 403 instead of being dropped.
- Replace `Source::task` with a batched `Source::tasks` that reads task bodies
  eight at a time.
- Load the field catalog and the capture in parallel, and show a loading
  toast as soon as the item is chosen.

Locally, capture went from 746 ms to 212 ms.

## How it was found

Measuring the flow after a user report that saving a template was slow:
local traces of the capture request, then production span timings.

## Prevention

`capture/test.rs` covers the batched source: a body missing from a batch
fails the capture. Both reads now have spans
(`project_template.capture.read_task_properties`,
`project_template.capture.read_tasks`) that record the task count, so a
regression shows up in traces. No test enforces a latency budget.

## Prior art

- [macro-inc/macro#13024](https://github.com/macro-inc/macro/pull/13024): added project templates and capture with per-task access checks and reads.
