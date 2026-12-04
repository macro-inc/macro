---
pr: 8764
title: "fix(agents): keep the session list refresh's row reads in one trace"
date: 2026-10-24
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/agent-session/list-sync.test.ts"
  - "apps/web/src/lib/queries/agent-session/list-sync.ts"
severity: user-facing
source: backfilled
---

# fix(agents): keep the session list refresh's row reads in one trace

[#8764](https://github.com/macro-inc/macro/pull/8764), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On deployed dev, each `agent_session.row_read` span from #8755 landed as a root span in its own trace, so one refresh pass was split across traces. For example, in Datadog `184795fc…` held the `agent_session.lists_refresh` pass and `defabbf8…` held that pass's row read. Only `agent_session.lists_refetch`, the first child, joined the pass. The pass now starts its phases from its own span (`span.span`) and passes it down to the row reads, as CRM import and notification navigation already do, because the browser's ambient context does not survive the pass's first `await`. A test pins the tree: the refetch and every row read are children of the pass. I'll confirm the single connected trace in Datadog once it deploys.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/agent-session/list-sync.test.ts`

## Prior art

_not recorded_
