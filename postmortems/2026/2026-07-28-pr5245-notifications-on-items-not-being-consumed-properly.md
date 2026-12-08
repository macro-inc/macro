---
pr: 5245
title: "fix(soup): notifications on items not being consumed properly"
date: 2026-07-28
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: enriched
---

# fix(soup): notifications on items not being consumed properly

[#5245](https://github.com/macro-inc/macro/pull/5245), merged 2026-07-28.

## Symptom

Consumers did not process notifications attached to GraphQL Soup items correctly.

## Root cause

`graphql-soup.ts` passed the raw metadata payload where notification consumers expected a tagged wrapper.

## Fix

The adapter sets `notification_metadata.tag` from the event type and places the payload in `content`. This matches the consumer's expected shape.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
