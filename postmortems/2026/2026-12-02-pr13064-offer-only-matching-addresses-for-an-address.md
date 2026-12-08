---
pr: 13064
title: "fix(channels): offer only matching addresses for an address typed after from:"
date: 2026-12-02
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/channel-find-query.test.ts"
  - "apps/web/src/features/channel/Channel/channel-find-query.ts"
severity: user-facing
source: enriched
---

# fix(channels): offer only matching addresses for an address typed after from:

[#13064](https://github.com/macro-inc/macro/pull/13064), merged 2026-12-02.

## Symptom

Typing a partial address after `from:` in channel Find could suggest other members whose names shared its prefix.

## Root cause

`channel-find-query.ts` ran name-prefix matching even when the term contained an address separator.

## Fix

The query always checks address prefixes and checks names only for terms without the address separator. Address input therefore matches addresses only.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Channel/channel-find-query.test.ts` covers partial address matching.

## Prior art

- [#13047](https://github.com/macro-inc/macro/pull/13047): changed viewer matching in the same sender suggestion function.
