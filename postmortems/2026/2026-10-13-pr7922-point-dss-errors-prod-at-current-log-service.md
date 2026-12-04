---
pr: 7922
title: "fix(monitoring): point dss-errors-prod at current log service"
date: 2026-10-13
area: "monitoring"
crates: []
paths:
  - "infra/stacks/monitoring/monitors/logs.ts"
severity: internal
source: backfilled
---

# fix(monitoring): point dss-errors-prod at current log service

[#7922](https://github.com/macro-inc/macro/pull/7922), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

`dss-errors-prod` ([1062128](https://us5.datadoghq.com/monitors/1062128)) queries `service:cloud-storage-service-prod ERROR*`. No logs have arrived under that service name in at least 15 days, so the monitor can't fire. DSS now logs as `service:cloud-storage-service env:prod`, with structured JSON. Because of that, `ERROR*` no longer means "error-level line": on the new tags it matches only "Internal server error" messages and one SQLx warning (1,129 lines in 7 days). It would have missed both real incidents this week. Its dev twin `dss-errors-dev` ([1013923](https://us5.datadoghq.com/monitors/1013923)) has the same problem.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `bun run check` (`tsc`) and `biome ci --error-on-warnings` on `stacks/monitoring` in `infra/` pass.
- Loaded the stack under Pulumi mocks: it still declares 37 monitors, and the two DSS monitors render the queries, thresholds and messages shown above.
- **Not run:** `validateMonitor` against Datadog. No Datadog API keys were available in this environment. The query strings were tested through Datadog log search, which counted the matching lines above. The provider validates them again during `pulumi preview`.


<div><a href="https://cursor.com/agents/bc-560d4826-913b-541b-91f4-e03ec327e000?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-560d4826-913b-541b-91f4-e03ec327e000&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
