---
pr: 12371
title: "fix(observability): link WAF events to traces and drop client IPs"
date: 2026-11-28
area: "observability"
crates: []
paths:
  - "infra/k8s/observability/cluster/README.md"
  - "infra/k8s/observability/cluster/manifests/prod/alloy-ingest/ConfigMap-alloy-ingest.yaml"
  - "infra/k8s/observability/cluster/modules/ingest-firehose.alloy"
severity: internal
source: enriched
---

# fix(observability): link WAF events to traces and drop client IPs

[#12371](https://github.com/macro-inc/macro/pull/12371), merged 2026-11-28.

## Symptom

WAF events in the observability ingest path lacked trace links and retained client addresses.

## Root cause

The Firehose receiver forwarded WAF payloads without extracting trace context or redacting address fields.

## Fix

In `modules/ingest-firehose.alloy`, identify WAF events and derive trace and span IDs from the trace header. Redact client addresses in request, rate-rule and forwarding metadata.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
