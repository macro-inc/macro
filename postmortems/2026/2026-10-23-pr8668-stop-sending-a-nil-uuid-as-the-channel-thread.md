---
pr: 8668
title: "fix(home): stop sending a nil uuid as the channel thread participant"
date: 2026-10-23
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/queries/home-query.ts"
  - "apps/web/src/features/home/queries/home-results.test.ts"
  - "apps/web/src/features/home/queries/home-search.test.ts"
  - "apps/web/src/features/home/queries/home-search.ts"
  - "apps/web/src/features/home/queries/use-home-query.test.ts"
  - "apps/web/src/features/home/queries/use-home-query.ts"
  - "apps/web/src/features/home/queries/use-home-unread-query.test.ts"
  - "apps/web/src/features/home/queries/use-home-unread-query.ts"
severity: user-facing
source: backfilled
---

# fix(home): stop sending a nil uuid as the channel thread participant

[#8668](https://github.com/macro-inc/macro/pull/8668), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

On dev every app load sent a `POST /dss/items/soup/ast` that came back 422:

```
Failed to deserialize the JSON body into the target type: error Tag at: 00000000-0000-0000-0000-000000000000 at line 1 column 1496
```

The request comes from Home's Signal query, which the navigation's Home unread badge also runs on every page, not only on Home. It filters channel threads with `{"Participant": userId ?? NIL_UUID}`. Until user-info loads, `userId` is undefined, so the client sends the nil UUID in a field the server parses as a `macro|<email>` user id (`ChannelThreadLiteral::Participant(MacroUserIdStr)`). The nom parser fails on the missing `macro` tag, which is the `error Tag` in the message. A second request with `macro|user@example.com` then succeeds, so the badge recovered, but each cold load paid for one rejected request. On the GraphQL transport the same placeholder fails `parse_macro_user_id`.

The server schema is right: a participant is a user id. The client was wrong to reuse the nil-UUID "match nothing" trick on a field that isn't a UUID. Datadog shows 22 soup/ast 422s on dev and 5 on prod over the last 72 hours. Spans don't log request bodies, so the prod field can't be confirmed, but the prod release `v2026.10.22.3` ships the same code.

## Fix

Follows the Channels Threads rail (`channels-view/queries/channel-threads.ts`), which sends the same `Participant` filter: it queries only once the viewer is known and never sends a placeholder.

- `useHomeEntitiesQuery` enables its Soup query only once the viewer is known. While it waits, the Home list reports loading (skeleton, pagination cutoff held), not an empty feed.
- The badge's GraphQL branch (`useHomeUnreadQuery`) also waits for the viewer. Until then it reports no unread.
- `buildHomeQuery` and `buildHomeSearchRequest` never write a placeholder into the participant field. Without a viewer they match no channel threads by thread id (`ThreadId = NIL`), the same exclusion `next-soup` uses for its inbox when the user id is missing.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/home/queries/home-results.test.ts`
- `apps/web/src/features/home/queries/home-search.test.ts`
- `apps/web/src/features/home/queries/use-home-query.test.ts`
- `apps/web/src/features/home/queries/use-home-unread-query.test.ts`

## Prior art

_not recorded_
