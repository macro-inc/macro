---
pr: 4944
title: "fix(web): keep ingested files out of the Things I did timeline"
date: 2026-07-16
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/activity-timeline/activity-view.tsx"
  - "apps/web/src/features/activity-timeline/entity-events.test.ts"
  - "apps/web/src/features/activity-timeline/entity-events.ts"
  - "apps/web/src/features/activity-timeline/feeds.ts"
  - "apps/web/src/features/activity-timeline/timeline-view.tsx"
severity: user-facing
source: enriched
---

# fix(web): keep ingested files out of the Things I did timeline

[#4944](https://github.com/macro-inc/macro/pull/4944), merged 2026-07-16.

## Symptom

The Activity tab's Things I did pane said users created ingested PDFs or edited PDFs they had only opened.

## Root cause

The attachment filter depended on `document_email` links that auto-parsed files lacked. The event mapper also treated viewer-driven `updatedAt` changes as edits.

## Fix

Limit authored events to Markdown, canvas, and task entities in the query, mapper, and live feed filter. This keeps non-authorable files out of the activity feed even if a WebSocket update bypasses the server filter.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/activity-timeline/entity-events.test.ts` covers PDFs and unknown files emitting no event, Markdown creation and editing, task verbs, and draft versus sent email verbs.

## Prior art

- [#4931](https://github.com/macro-inc/macro/pull/4931): It introduced the created and edited event split used by the pane.
