---
pr: 11355
title: "fix(agent-session-view): match deploy runs whatever their conclusion"
date: 2026-11-18
area: "agent-session-view"
crates: []
paths:
  - "tooling/agent-session-view/AGENTS.md"
  - "tooling/agent-session-view/markdown_export.py"
  - "tooling/agent-session-view/reconstruct.py"
  - "tooling/agent-session-view/template.html"
  - "tooling/agent-session-view/test_agent_session_view.py"
severity: internal
source: backfilled
---

# fix(agent-session-view): match deploy runs whatever their conclusion

[#11355](https://github.com/macro-inc/macro/pull/11355), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

`--reconstruct` finds the commit that served a turn by matching the harness task definition's registration time to the "Deploy Production Release" run that registered it. The lookup kept only runs that concluded `success`. The last three production releases all concluded `failure`, because one unrelated Cloudflare worker job failed, even though every service including the harness deployed. So a harness task registered at 18:55:51Z during the v2026.11.18.0 run (18:24–19:02Z) matched nothing. The fallback then chose the last *successful* deploy, two days and three releases older, and the macro prompt and `<macro_sdk>` showed a false mismatch.

## Fix

- Match the registration against production deploy runs of every conclusion. A non-success conclusion is named in the reason. A run that is still in progress counts as open-ended.
- Without a match, infer the **newest release deployed before the turn**: one whose deploy run finished before the turn, or, if no run is listed for it, one published before the turn. Releases are ordered by when they started deploying, and a re-run counts from its start. Prereleases are skipped. This is labelled `inferred` instead of `closest`, with the reason.
- Odd `aws`/`gh` output becomes a handled error instead of crashing the export. An inferred commit is worked out per turn instead of being cached per task.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `tooling/agent-session-view/test_agent_session_view.py`

## Prior art

_not recorded_
