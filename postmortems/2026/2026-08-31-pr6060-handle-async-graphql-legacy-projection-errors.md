---
pr: 6060
title: "fix(web): handle async-graphql legacy projection errors"
date: 2026-08-31
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: enriched
---

# fix(web): handle async-graphql legacy projection errors

[#6060](https://github.com/macro-inc/macro/pull/6060), merged 2026-08-31.

## Symptom

GraphQL requests could miss the legacy projection retry, and subscriptions could send the client-only `cacheOnly` directive.

## Root cause

`graphql-soup.ts` recognized too few forms of the missing-projection error and printed subscription documents with their local directives intact.

## Fix

Recognize the legacy projection errors and remove client-only directives from documents for both HTTP and subscriptions. Retry compatible requests with the legacy projection when needed.

## How it was found

_not recorded_

## Prevention

`service-storage/graphql-soup.test.ts` exercises alternate unknown-field messages and network document handling.

## Prior art

None found.
