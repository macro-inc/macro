---
pr: 1685
title: "fix: DCS update connection gateway table env var + add perms"
date: 2026-02-25
area: "repo"
crates: []
paths:
  - "infra/stacks/connection-gateway/index.ts"
  - "infra/stacks/document-cognition-service/document-cognition-service.ts"
  - "infra/stacks/document-cognition-service/index.ts"
severity: internal
source: enriched
---

# fix: DCS update connection gateway table env var + add perms

[#1685](https://github.com/macro-inc/macro/pull/1685), merged 2026-02-25.

## Symptom

_not recorded_

## Root cause

The document cognition service stack did not consume the connection-gateway table name or include its access policy in the task role's managed policies.

## Fix

The connection-gateway stack exports the table name and policy ARN. The document cognition stack sets `CONNECTION_GATEWAY_TABLE` from that name and adds the exported policy to its role in `document-cognition-service.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
