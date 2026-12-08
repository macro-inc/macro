---
pr: 12385
title: "fix(observability): stop WAF client addresses reaching Loki under unlisted headers"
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

# fix(observability): stop WAF client addresses reaching Loki under unlisted headers

[#12385](https://github.com/macro-inc/macro/pull/12385), merged 2026-11-28.

## Symptom

Client addresses could reach Loki in WAF log fields that were outside the redaction rules.

## Root cause

The pipeline relied on a fixed list of address headers and patterns for one JSON layout.

## Fix

The observability configuration redacts header and match values by default, with a limited safe allowlist. It masks remaining address literals and reads trace context from the request header collection.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#12371](https://github.com/macro-inc/macro/pull/12371): introduced WAF trace linking and the initial address redactions.
