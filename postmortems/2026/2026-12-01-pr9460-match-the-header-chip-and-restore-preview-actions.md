---
pr: 9460
title: "fix(pr): match the header chip and restore preview actions"
date: 2026-12-01
area: "pr"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/AgentPullRequestChip.tsx"
  - "apps/web/src/features/block-agent/component/AgentSessionChipShell.tsx"
  - "apps/web/src/features/block-pr/component/Block.tsx"
  - "docs/agent-guide/pull-requests.md"
severity: user-facing
source: enriched
---

# fix(pr): match the header chip and restore preview actions

[#9460](https://github.com/macro-inc/macro/pull/9460), merged 2026-12-01.

## Symptom

The session pull request chip had a different edge and shadow from nearby actions. Home's pull request preview also lacked its header controls.

## Root cause

The chip used a flat shell, and the pull request actions stayed in the detail body even when Home supplied a header.

## Fix

Render `AgentPullRequestChip` in the shared header action frame. Portal Share, pull request actions, Changes, and details into the host header when present.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
