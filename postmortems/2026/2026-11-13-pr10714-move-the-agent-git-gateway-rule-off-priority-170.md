---
pr: 10714
title: "fix(infra): move the agent git gateway rule off priority 170"
date: 2026-11-13
area: "infra"
crates: []
paths:
  - "infra/packages/shared/src/gateway_priorities.ts"
severity: internal
source: backfilled
---

# fix(infra): move the agent git gateway rule off priority 170

[#10714](https://github.com/macro-inc/macro/pull/10714), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

#10283 gave `AGENT_GIT_SERVICE` gateway priority 170. On the dev gateway listener, 170 is already held by `/gitai` (gitai-service, deployed to dev from #10662). Deploy on Push for agent-harness-service fails with `PriorityInUse: Priority '170' is currently in use` (run 43466922172), so agent teammates aren't on dev.

## Fix

Use the next free priority, 180. #10662 keeps 170; the uniqueness check in `gateway_priorities.ts` will flag any further collision when it merges.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
