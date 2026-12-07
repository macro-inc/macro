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
source: enriched
---

# fix(databases): let channel query controls handle clicks and Enter

[#7413](https://github.com/macro-inc/macro/pull/7413), merged 2026-10-02.

## Symptom

Embedded database question clicks could be intercepted and Enter could send the surrounding channel message.

## Root cause

The decorator lacked an interactive marker, and the delegated question key handler ran too late to stop the composer.

## Fix

Mark interactive areas in `DatabaseQuery.tsx`. In `query-editor.tsx`, handle Enter through native key listeners and stop propagation before asking or accepting an answer.

## How it was found

The behavior was reproduced in Chromium with composer interception and mocked question generation.

## Prevention

`apps/web/src/features/database-query/views/query-editor.test.tsx` and the decorator's `DatabaseQuery.test.tsx` cover Enter and click propagation.

## Prior art

None found.
