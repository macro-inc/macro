---
pr: 8996
title: "fix(agents): make activity text shimmer evenly"
date: 2026-10-28
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-agent/ui/TextShimmer.tsx"
  - "apps/web/src/index.css"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): make activity text shimmer evenly

[#8996](https://github.com/macro-inc/macro/pull/8996), merged 2026-10-28.

## Symptom

Agent activity text could show a second shimmer highlight at one edge. Switching from Working to Thinking also restarted the sweep.

## Root cause

The gradient repeated and each new status mount started its animation from the beginning.

## Fix

Disable repetition and adjust the sweep endpoints in `index.css`. Set a page-clock-based negative animation delay in `TextShimmer.tsx` so new status mounts continue the same phase.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
