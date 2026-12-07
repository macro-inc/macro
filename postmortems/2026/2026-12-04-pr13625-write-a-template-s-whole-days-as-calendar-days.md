---
pr: 13625
title: "fix(projects): write a template's whole days as calendar days"
date: 2026-12-04
area: "projects"
crates:
  - "document_storage_service"
  - "project_templates"
  - "properties"
paths:
  - "crates/project_templates/AGENTS.md"
  - "crates/project_templates/src/application.rs"
  - "crates/project_templates/src/application/test.rs"
  - "crates/project_templates/src/capture.rs"
  - "crates/project_templates/src/capture/test.rs"
  - "crates/properties/AGENTS.md"
  - "docs/agent-guide/tasks.md"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/api/project_templates.rs"
  - "services/document_storage_service/src/server.rs"
  - "services/document_storage_service/src/service/project_templates.rs"
  - "postmortems/2026/2026-12-04-pr13625-write-a-template-s-whole-days-as-calendar-days.md"
severity: user-facing
source: written
---

# fix(projects): write a template's whole days as calendar days

[#13625](https://github.com/macro-inc/macro/pull/13625), merged 2026-12-04.

## Symptom

A project made from a template showed its dates, and its starter tasks' dates, a day early to anyone west of whoever applied it. Saving a project whose days were held at 00:00 UTC as a template captured them a day early west of UTC.

## Root cause

Template application turned each planned calendar day into the day's local midnight in the applier's zone (`project_dates` and DSS `calendar_date`), an instant that falls on the previous day further west. The whole-day dates rollout from #13410 and #13446 reads only values held at exactly 00:00 UTC as their own day, and nothing in template application wrote that form. Capture and the explicit-date reader took a date's day from its instant in the zone, which for a day held at 00:00 UTC is the previous day west of UTC.

## Fix

`application::whole_day` writes 00:00 UTC of the day for an applier with `enable-whole-day-dates`, and local midnight otherwise. The rollout is asked once when a new plan is admitted and kept per starter task (`PreparedTask::calendar_days`), so retries write the same instants. Explicit and captured dates are read with `DateValue::day_in`.

## How it was found

Code reading of every whole-day writer while fixing the same symptom for agents, the SDK and imports (#13446).

## Prevention

`crates/project_templates/src/application/test.rs` and `crates/project_templates/src/capture/test.rs` cover both conventions, explicit dates held at 00:00 UTC and at local midnight, and a plan stored before the change; they fail with the old instant-based reading.

## Prior art

- [#13446](https://github.com/macro-inc/macro/pull/13446) postmortems/2026/2026-12-04-pr13446-whole-days-as-calendar-days-for-agents-imports-and-the-sdk.md: other whole-day writers moved to 00:00 UTC behind the same rollout port.
- [#13410](https://github.com/macro-inc/macro/pull/13410) postmortems/2026/2026-12-03-pr13410-read-whole-day-dates-as-one-calendar-day-for.md: readers settled on 00:00 UTC as the whole-day convention; a writer that keeps local midnight is still read by its instant.
- Pattern: a whole-day value handled as an instant (#9186, #13410, #13446, this PR).
