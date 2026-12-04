---
pr: 4786
title: "fix(soup): hydrate tags on call records in the soup feed"
date: 2026-07-13
area: "soup"
crates:
  - "soup"
paths:
  - "crates/soup/src/domain/service.rs"
severity: user-facing
source: backfilled
---

# fix(soup): hydrate tags on call records in the soup feed

[#4786](https://github.com/macro-inc/macro/pull/4786), merged 2026-07-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Calls are a foreign soup entity fetched from the call service and chained into the feed, so they bypassed the native `populate_properties` pass that hydrates documents/chats/projects. Their `properties` came back empty, so tag chips never rendered and the client-side tag gate matched nothing. Populate entity properties on the call items after fetch, mirroring the CRM-company handler. Follow-up to #4703.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
