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
source: enriched
---

# fix(agent-session-view): match deploy runs whatever their conclusion

[#11355](https://github.com/macro-inc/macro/pull/11355), merged 2026-11-18.

## Symptom

Agent session reconstruction could select an older release and report false prompt or SDK differences.

## Root cause

The registration-time lookup in `reconstruct.py` kept only successful workflows. A release could still deploy the harness while an unrelated job marked the run failed.

## Fix

Match registration times against deployments of every conclusion, treating in-progress runs as open-ended. Use the latest prior deployment as the inferred fallback and expose the match reason in exports.

## How it was found

A recorded harness registration fell within a failed workflow whose harness deploy had succeeded.

## Prevention

`tooling/agent-session-view/test_agent_session_view.py` covers deployment matching and inferred fallback.

## Prior art

None found.
