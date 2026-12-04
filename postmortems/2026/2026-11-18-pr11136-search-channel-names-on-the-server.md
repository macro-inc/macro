---
pr: 11136
title: "fix(sdk): search channel names on the server"
date: 2026-11-18
area: "sdk"
crates:
  - "sdk"
paths:
  - "packages/sdk/src/entities/channels/channel.ts"
  - "packages/sdk/src/entities/channels/namespace.test.ts"
  - "packages/sdk/src/entities/channels/namespace.ts"
  - "packages/sdk/src/entities/search/exclusions.ts"
  - "packages/sdk/src/entities/search/namespace.ts"
severity: user-facing
source: backfilled
---

# fix(sdk): search channel names on the server

[#11136](https://github.com/macro-inc/macro/pull/11136), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

`macro.channels.search(query)` defaults to name search, and name search paged every channel the user belongs to through `GET /comms/channels` (100 per page) and matched names in the SDK. Users with ~16k channel memberships pay 150-162 requests and 4-5 s of server time per search, even for a term that matches nothing, and agent programs repeat it per term: one sampled execution ran five searches, 765 list requests and 22.6 s of list server time out of 27.8 s.

The server already has a viewer-scoped channel name search (unified search with `search_on: 'name'`, matched in Postgres by `crates/channels` `match_channel_names`, bounded in #11108); the SDK never used it.

Before / after (`src/entities/channels/namespace.test.ts`, fake transport counting requests):

```
before: name search asks the server for channel names in one request
- []                     (expected no /comms/channels requests)
+ [ {limit:100}, {limit:100, cursor:'cursor-2'}, {limit:100, cursor:'cursor-3'} ]
(fail)
after:  3 pass, 0 fail
```

## Fix

- `ChannelNamespace.search` routes every mode through `Channel.search`; name mode is one `POST /search` per page of matches.
- Channel searches leave every other kind out of the request (nil-id exclusions, the same ones `macro.search` uses, moved to `search/exclusions.ts`), so the server stops searching documents and email for hits the SDK dropped anyway. This also helps content mode.
- A blank query keeps its old meaning (every channel) by listing, since the server rejects blank queries.
- Semantics shift slightly for the better: the server matches every word of the query against the name the viewer sees, including direct messages named after the other member, which the old client-side match on the stored name missed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/src/entities/channels/namespace.test.ts`

## Prior art

_not recorded_
