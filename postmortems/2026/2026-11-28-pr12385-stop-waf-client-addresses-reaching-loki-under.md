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
source: backfilled
---

# fix(observability): stop WAF client addresses reaching Loki under unlisted headers

[#12385](https://github.com/macro-inc/macro/pull/12385), merged 2026-11-28.

## Symptom

_not recorded_

## Root cause

https://github.com/macro-inc/macro/pull/12371 links AWS WAF events to their traces and redacts client addresses before they reach Loki. It redacts the headers on a list of address header names, and any header off the list keeps its address. Even in AWS's own compact JSON, a lab event kept the address under `x-originating-ip`, `x-envoy-external-address`, `CloudFront-Viewer-Address`, `X-Azure-ClientIP`, `X-AppEngine-User-IP`, `remote_addr`, `X-Vercel-Proxied-For`, a `referer` that carried it, and a rule match's `matchedData` on `x-forwarded-for`. A longer list keeps missing names, so this keeps only the values of headers known to hold no address.

The patterns also matched only compact JSON with each entry's fields in AWS's order. Real events are written that way, so that part is hardening. And the trace came from the first well-formed `traceparent` anywhere in the event: a rate-based rule's custom key comes before the request, and a zero parent ID still set the trace, leaving one with no span.

## Fix

All in `modules/ingest-firehose.alloy`, on WAF log groups (`aws-waf-logs-*`) only:

- Every header, custom key and rule-match `matchedData` value reads `redacted`, unless it is a header kept as is: `host`, `user-agent`, `accept` and `accept-*`, `content-type`, `content-length`, `origin`, `x-forwarded-proto`, `x-forwarded-host`, `x-forwarded-port`, `traceparent`, `tracestate`, `x-amzn-trace-id`, `x-request-id`, `cache-control`, `pragma`, `connection`, `upgrade`, `x-requested-with`, `sec-fetch-*`, `sec-ch-ua` and `sec-ch-ua-*`, in any case. Custom keys of another type than `HEADER` (`IP`, `FORWARDED_IP`, `QUERY_ARG`, ...) and matches outside the headers are redacted whatever their name, as are `clientIp` and a rate-based rule's `limitValue`.
- Then any IPv4 or IPv6 address standing on its own is redacted (an IPv6 one with an IPv4 tail as a whole), a run of them as one, also after a JSON escape such as `\t` or after `ip:`. A run of digits, dots and colons that ends the body is redacted too. So a record the patterns can't read (one cut off mid-value) loses its addresses, and so does a kept header that carries one. A version such as `Chrome/131.0.0.0` or `312.1.0.34.111`, a time, WAF's own ARNs and account IDs stay. A four-part version in quotes or after a space, such as the placeholder brand's `"24.0.0.0"` in `sec-ch-ua-full-version-list`, reads `redacted`. An address run straight into a letter (`10.0.0.1x`) isn't caught.
- The trace and span ID come from the first `traceparent` in `httpRequest.headers`, lower-cased, as Datadog's WAF pipeline takes it. WAF logs only the requests it blocked or challenged, and the header names the caller's trace (a browser's or another service's). A first header that can't name a trace gives no IDs: a value that isn't a string, version `ff`, an all-zero ID, or anything after the flags on version `00`. A later `traceparent` is not read.
- Every pattern allows whitespace around JSON colons and commas, either field order within an entry and other fields in between. Quoted strings are skipped whole, so a brace or `"value"` inside another field's string doesn't end a match.

WAF's logging config redacts credential headers, and the path and query string only where AWS applies that to the event (the cloud-storage-service `WAF_RUNBOOK.md`), so `uri` and `args` can still show them. The cluster README describes the same rules, and the rendered ConfigMap is regenerated.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
