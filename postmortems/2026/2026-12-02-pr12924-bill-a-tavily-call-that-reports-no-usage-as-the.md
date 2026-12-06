---
pr: 12924
title: "fix(web-search): bill a Tavily call that reports no usage as the basic call"
date: 2026-12-02
area: "web-search"
crates:
  - "web_search"
paths:
  - "crates/web_search/src/outbound/tavily.rs"
  - "crates/web_search/src/outbound/tavily/test.rs"
severity: user-facing
source: enriched
---

# fix(web-search): bill a Tavily call that reports no usage as the basic call

[#12924](https://github.com/macro-inc/macro/pull/12924), merged 2026-12-02.

## Symptom

Tavily calls with no usage field lacked a credit value for billing.

## Root cause

The Tavily adapter used `response.usage.map`, so a missing usage object produced no charge value.

## Fix

In `web_search/src/outbound/tavily.rs`, search and extract use `credits_or_floor`. The adapter uses the minimum charge when usage is absent.

## How it was found

_not recorded_

## Prevention

`web_search/src/outbound/tavily/test.rs` checks the fallback credit.

## Prior art

None found.
