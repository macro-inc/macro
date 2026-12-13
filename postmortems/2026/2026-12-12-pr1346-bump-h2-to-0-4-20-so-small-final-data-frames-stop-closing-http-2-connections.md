---
pr: 1346
title: "fix(deps): bump h2 to 0.4.20 so small final DATA frames stop closing HTTP/2 connections"
date: 2026-12-12
area: "deps"
crates:
  - "image_proxy_service"
paths:
  - "Cargo.lock"
  - "deny.toml"
  - "postmortems/2026/2026-12-12-pr1346-bump-h2-to-0-4-20-so-small-final-data-frames-stop-closing-http-2-connections.md"
severity: user-facing
source: written
---

# fix(deps): bump h2 to 0.4.20 so small final DATA frames stop closing HTTP/2 connections

[#1346](https://github.com/macro-inc/macro-internal/pull/1346).

## Symptom

image-proxy-service returned 502s and fired its error-log and span-error
anomaly alerts. Its spans showed `http2 error ... detected excessive load
generating behavior (too_many_data_frames)` on requests to one image host.

## Root cause

h2 0.4.16, pulled in for RUSTSEC-2026-0258, added a budget for small DATA
frames but also counted a response's final END_STREAM frame against it. When
many short 404 bodies arrived on one pooled HTTP/2 connection, the budget ran
out. Our own client then sent GOAWAY `ENHANCE_YOUR_CALM` and failed every
request still open on that connection.

## Fix

Lock h2 0.4.20, which has 0.4.17's fix for end-of-stream frames and the later
budget tuning.

## How it was found

The alert, then the service's error spans grouped by error message: most of
the non-404 errors were this h2 error, and each burst came right after a run
of upstream 404s. The h2 changelog and `counts.rs` confirmed the cause.

## Prevention

Read a dependency's next patch releases when a security bump lands on a
fresh `.0`-style fix release; that change shipped with bugs fixed within days.

## Prior art

#5712 (RUSTSEC-2026-0258 bump to 0.4.16) introduced the affected version.
#1182 stopped the same 404 storm from marking spans as errors and made browsers
cache the refusals.
