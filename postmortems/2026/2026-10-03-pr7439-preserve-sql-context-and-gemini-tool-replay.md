---
pr: 7439
title: "fix(databases): preserve SQL context and Gemini tool replay"
date: 2026-10-03
area: "databases"
crates:
  - "agent"
  - "document_cognition_service"
  - "prompt"
  - "web"
paths:
  - "apps/web/src/features/database-query/queries/query-source.test.tsx"
  - "apps/web/src/lib/service-clients/service-cognition/database-query-prompt.ts"
  - "apps/web/src/lib/service-clients/service-cognition/database-query.test.ts"
  - "crates/agent/src/model/gemini.rs"
  - "crates/agent/src/model/gemini/test.rs"
  - "crates/prompt/src/databases.md"
  - "crates/prompt/src/databases.rs"
  - "crates/prompt/src/databases/test.rs"
  - "crates/prompt/src/lib.rs"
  - "docs/AGENT_GUIDE/databases.md"
  - "services/document_cognition_service/src/api/structured_completion.rs"
  - "services/document_cognition_service/src/api/tool_selection.rs"
  - "services/document_cognition_service/src/api/tool_selection/test.rs"
severity: user-facing
source: backfilled
---

# fix(databases): preserve SQL context and Gemini tool replay

[#7439](https://github.com/macro-inc/macro/pull/7439), merged 2026-10-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`/database` could finish discovering and querying data, then fail with a generic Gemini 400 while formatting the answer. Persisted tool history paired results by an internal ID, which Rig serialized as Gemini's function response name (`fc_QueryDatabase` instead of `QueryDatabase`). Restore each result's actual function name at the Gemini adapter boundary, preserving separate call IDs and signatures for both streaming and non-streaming requests.

Both database completion phases now receive the registered tools' full schema reference, including the authoritative SQL dialect. The frontend retains presentation and source-selection instructions but drops its stale grammar copy. Read-only questions still receive only discovery/read capabilities. Shared database guidance now uses SQL instead of deleted schema tools.

Validation:
- Datadog: the six-turn run completed at 20:08:07.426 UTC on Oct 3; formatting failed 175 ms later.
- Native Gemini probe using synthetic data: mismatched function response name returned the exact 400; changing only that name returned 200.
- 163 agent tests; 24 prompt tests; cognition service tests (48 library, 1 env test, 48 binary; 2 existing ignored).
- Serialized HTTP regressions exercise persisted parallel success/error tool results in both Gemini paths.
- 8 frontend transport/source tests, full TypeScript check, `just check`, and five review lenses passed.
- Chromium with the real query editor and mocked cognition/row reads: shared-reference request, aliased SQL result, and live query insertion passed.

Hexagonal boundaries checked: provider formatting stays in the Gemini adapter, prompt/tool composition stays in the service composition layer, and database authorization remains in the existing services. No data migration or hosted data mutation.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/database-query/queries/query-source.test.tsx`
- `apps/web/src/lib/service-clients/service-cognition/database-query.test.ts`

## Prior art

_not recorded_
