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
source: backfilled
---

# fix(observability): link WAF events to traces and drop client IPs

[#12371](https://github.com/macro-inc/macro/pull/12371), merged 2026-11-28.

## Symptom

_not recorded_

## Root cause

https://github.com/macro-inc/macro/pull/12343 subscribes the cloud-storage WAF's log group (blocked and challenged requests) to the Firehose stream, so its events reach Loki through the receiver merged in https://github.com/macro-inc/macro/pull/12341. They would arrive as raw JSON: Datadog's WAF pipeline links each event to its trace from the `traceparent` header, and Grafana's copy wouldn't. Grafana's copy would also keep the client's IP address, which no log in Loki should hold.

## Fix

For log groups named `aws-waf-logs-*`, the Firehose receiver (`modules/ingest-firehose.alloy`) now:

- sets the record's trace and span ID from the `traceparent` header, whatever the header name's case, the way Datadog's pipeline does. Grafana's trace link on Loki records uses the record's `trace_id`;
- replaces with `redacted` the value of `clientIp`, of a rate-based rule's `limitValue` (the address, when the rule counts by IP) and of its `IP` or `FORWARDED_IP` custom key, and of every header (or `HEADER` custom key) whose name is about forwarding or a client address (`x-forwarded-for`, `x-original-forwarded-for`, `forwarded`, `cf-connecting-ip`, `fastly-client-ip`, `x-real-ip`, ...). The match handles escaped quotes, such as a quoted IPv6 address in `Forwarded`, so the body stays valid JSON.

Other log groups are unchanged. Datadog keeps its own copy, address included; this changes only Grafana's.

The cluster README describes it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
