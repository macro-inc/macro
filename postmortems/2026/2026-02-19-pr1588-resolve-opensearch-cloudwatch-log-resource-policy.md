---
pr: 1588
title: "fix(infra): resolve OpenSearch CloudWatch log resource policy"
date: 2026-02-19
area: "infra"
crates: []
paths:
  - "infra/stacks/opensearch/index.ts"
severity: internal
source: enriched
---

# fix(infra): resolve OpenSearch CloudWatch log resource policy

[#1588](https://github.com/macro-inc/macro/pull/1588), merged 2026-02-19.

## Symptom

The OpenSearch stack failed to enable CloudWatch log publishing.

## Root cause

The log resource policy in `infra/stacks/opensearch/index.ts` serialized unresolved
Pulumi outputs, producing invalid log group resources in the JSON.

## Fix

`opensearchLogsPolicy` resolves all three log group ARNs with `pulumi.all` before
serialization. It adds the resource suffix to the resolved strings so the policy grants
log publishing access to the correct groups.

## How it was found

The PR records the CloudWatch log-publishing failure when OpenSearch applied the
configuration.

## Prevention

No new regression test added.

## Prior art

None found.
