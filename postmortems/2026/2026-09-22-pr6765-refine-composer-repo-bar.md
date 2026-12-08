---
pr: 6765
title: "fix: refine composer repo bar"
date: 2026-09-22
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/agents-view.css"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix: refine composer repo bar

[#6765](https://github.com/macro-inc/macro/pull/6765), merged 2026-09-22.

## Symptom

The repository bar was inset on Home and Agents.

## Root cause

The composer styling in `agents-view.css` applied inline margins to the bar.

## Fix

The CSS makes the repository bar span the drawer width and adds side and bottom borders. The docs describe the updated layout.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
