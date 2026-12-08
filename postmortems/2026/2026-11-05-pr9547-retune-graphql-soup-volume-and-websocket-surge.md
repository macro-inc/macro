---
pr: 9547
title: "fix(monitoring): retune graphql soup volume and websocket surge monitors"
date: 2026-11-05
area: "monitoring"
crates: []
paths:
  - "infra/stacks/monitoring/README.md"
  - "infra/stacks/monitoring/monitors/graphql-soup.ts"
severity: internal
source: enriched
---

# fix(monitoring): retune graphql soup volume and websocket surge monitors

[#9547](https://github.com/macro-inc/macro/pull/9547), merged 2026-11-05.

## Symptom

The GraphQL Soup volume and WebSocket monitors paged or flapped during ordinary traffic after rollout.

## Root cause

Their thresholds were based on pre-rollout traffic, and they lacked recovery thresholds for changes around the boundary.

## Fix

Raise the request and upgrade thresholds in `infra/stacks/monitoring/monitors/graphql-soup.ts`. Add warning and critical recovery thresholds while keeping the 15-minute evaluation window.

## How it was found

Production monitor history and 14 days of request metrics showed alerts during normal traffic.

## Prevention

The monitor definitions add recovery thresholds for request volume and WebSocket upgrades.

## Prior art

- [#9122](https://github.com/macro-inc/macro/pull/9122): It adjusted other monitoring thresholds to avoid paging on normal load.
