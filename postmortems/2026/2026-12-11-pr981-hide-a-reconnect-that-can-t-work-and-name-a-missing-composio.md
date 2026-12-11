---
pr: 981
title: "fix(connections): hide a Reconnect that can't work and name a missing Composio auth config"
date: 2026-12-11
area: "connections"
crates:
  - "web"
  - "source_composio"
paths:
  - "apps/web/src/features/settings/connections/ai-grant-actions.tsx"
  - "apps/web/src/features/settings/connections/ai-grant-actions.test.tsx"
  - "apps/web/src/features/settings/connections/ai-provider.tsx"
  - "apps/web/src/features/settings/connections/model.ts"
  - "apps/web/src/features/settings/connections/model.test.ts"
  - "apps/web/src/features/settings/connections/badges.test.tsx"
  - "apps/web/src/features/settings/connections/integration-items.test.tsx"
  - "crates/integrations/sources/source_composio/src/source.rs"
  - "crates/integrations/sources/source_composio/src/source/test.rs"
  - "docs/runbooks/composio.md"
  - "postmortems/2026/2026-12-11-pr981-hide-a-reconnect-that-can-t-work-and-name-a-missing-composio.md"
severity: user-facing
source: written
---

# fix(connections): hide a Reconnect that can't work and name a missing Composio auth config

[#981](https://github.com/macro-inc/macro-internal/pull/981).

## Symptom

On dev, Settings > Integrations > Slack showed a Composio Slack connection as
"Needs reconnecting", and its Reconnect button only ended in "Failed to
connect Slack".

## Root cause

The Composio project's `slack` auth config had been disabled in the dashboard
(a `slackbot` config made in its place). The source lists only enabled
configs, so the catalog's serving row `composio`/`slack` matched nothing: the
held account read as needing reconnection and a connect was refused as
`slack is not in the catalog` (404). The featured app page offered Reconnect
for every held connection (`!notHeld() || offer().connectable`), ignoring the
server's `connectable: false`.

## Fix

Enabling the same auth config again restored the connection on dev (no code
needed). The featured page now hides Reconnect and Grant access when the
server says connecting again goes nowhere, and a Composio connect to a
toolkit with no enabled auth config logs the toolkit and answers
`connectMisconfigured` (502) instead of "not in the catalog".

## How it was found

A user report on dev, reproduced by calling the connect route as a dev test
user and reading the Composio project's auth configs.

## Prevention

Unit tests for the hidden Reconnect and the misconfigured refusal; the
Composio runbook says only re-enabling the same config restores its
connections and that `slackbot` never serves `slack`.

## Prior art

None found.
