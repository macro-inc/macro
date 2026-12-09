---
pr: 215
title: "fix(infra): protect the connector client resources from deploys that omit the component"
date: 2026-12-09
area: "infra"
crates:
  - "agent-harness-service"
paths:
  - "infra/stacks/agent-harness-service/connector_client.ts"
  - "infra/stacks/agent-harness-service/connector_client.test.ts"
  - "infra/stacks/agent-harness-service/index.ts"
severity: internal
source: written
---

# fix(infra): protect the connector client resources from deploys that omit the component

[#215](https://github.com/macro-inc/macro-internal/pull/215).

## Symptom

A dev deploy of agent-harness-service from a hotfix branch cut before the
connector client existed deleted its signing keys, aliases, PrivateLink
endpoint, security group, role policies and Doppler values. Only the grant key
survived.

## Root cause

Pulumi deletes whatever the program no longer declares. Only the grant key was
protected in dev, and Pulumi checks protection per delete as it runs, so the
unprotected resources were gone before the protected key stopped the run.

## Fix

Every resource in `ConnectorClient`, and the component, is `protect: true` in
every stack: a deploy that omits the component fails on them and deletes
nothing, and they stay in state, so the next deploy that declares it is a no-op.

## How it was found

The hotfix deploy's Pulumi log listed the deletions.

## Prevention

`connector_client.test.ts` checks on Pulumi mocks that every resource the
component creates is protected.

## Prior art

None found.
