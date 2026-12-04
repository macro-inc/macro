---
pr: 7413
title: "fix(databases): let channel query controls handle clicks and Enter"
date: 2026-10-02
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/src/features/database-query/views/query-editor.test.tsx"
  - "apps/web/src/features/database-query/views/query-editor.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DatabaseQuery.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DatabaseQuery.tsx"
  - "docs/AGENT_GUIDE/channels.md"
  - "docs/AGENT_GUIDE/databases.md"
severity: user-facing
source: backfilled
---

# fix(databases): let channel query controls handle clicks and Enter

[#7413](https://github.com/macro-inc/macro/pull/7413), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Embedded database questions now retain their clicks and handle Enter before the channel composer intercepts the event. Database decorators use the existing interactive-control marker, and the question editor handles Enter with native listeners so asking or accepting an answer cannot submit the surrounding message. This also restores the same controls in other shared editor hosts.

Validation: 33 focused query-editor/decorator tests, full frontend TypeScript, `just check`, and five review lenses passed. Chromium exercised real QueryEditor controls under composer event interception: Enter generated and accepted an answer without sending, and Ask/Insert clicks reached their handlers. Network generation was mocked; the provider-side `/database` error is fixed separately in #7409. Updated channel/database interaction guides.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/database-query/views/query-editor.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DatabaseQuery.test.tsx`

## Prior art

_not recorded_
