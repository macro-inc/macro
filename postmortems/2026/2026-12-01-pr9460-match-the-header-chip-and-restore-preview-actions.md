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
source: backfilled
---

# fix(pr): match the header chip and restore preview actions

[#9460](https://github.com/macro-inc/macro/pull/9460), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

The session header's pull request chip used a flat pill, so its edge and shadow did not match Share and Changes. Opening a pull request from Home also left that preview header without Share, the pull request actions, Changes, or details.

## Fix

- Render the session pull request chip, including the GitHub fallback link, in the same raised header action frame as Share and Changes.
- Leave the linked task chip on its existing pill.
- Portal the pull request preview's Share, action, Changes, and details controls into the host header. Home's inline preview uses that header. Hosts without one keep the in-block bar.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
