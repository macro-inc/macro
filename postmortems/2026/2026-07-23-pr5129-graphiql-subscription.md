---
pr: 5129
title: "fix graphiql subscription"
date: 2026-07-23
area: "unknown"
crates:
  - "document_storage_service"
paths:
  - "services/document_storage_service/src/api/graphql_soup.rs"
severity: user-facing
source: enriched
---

# fix graphiql subscription

[#5129](https://github.com/macro-inc/macro/pull/5129), merged 2026-07-23.

## Symptom

Subscriptions from the GraphiQL playground attempted to connect to the wrong websocket URL.

## Root cause

The playground handler used a fixed subscription path instead of the request path that served the page.

## Fix

In `services/document_storage_service/src/api/graphql_soup.rs`, `graphiql` reads `OriginalUri` and passes the endpoint into `graphiql_source`. The subscription endpoint derives from that path by adding `/ws`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
