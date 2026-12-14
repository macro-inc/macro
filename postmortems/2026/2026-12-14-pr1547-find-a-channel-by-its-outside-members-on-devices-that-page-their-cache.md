---
pr: 1547
title: "fix(search): find a channel by its outside members on devices that page their cache"
date: 2026-12-14
area: "search"
crates:
  - "web"
  - "cache_core"
paths:
  - "apps/web/src/lib/queries/soup/sync/lane-queries.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/channel-directory.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "crates/local_cache/cache_core/tests/search.rs"
  - "postmortems/2026/2026-12-14-pr1547-find-a-channel-by-its-outside-members-on-devices-that-page-their-cache.md"
severity: user-facing
source: written
---

# fix(search): find a channel by its outside members on devices that page their cache

[#1547](https://github.com/macro-inc/macro-internal/pull/1547).

## Symptom

In production, Cmd+K listed no channel when the query matched only the company
of one of its members from outside the viewer's team, while the Search page,
which asks the server, found it. On dev the same search listed the channel.

## Root cause

#1170 delivered a channel's outside members to devices only through the
streamed cache sync's channel lane (`SoupBackfillSyncChannelsWithMembers`).
Devices without the `enable-streamed-cache-sync` flag fill channels through the
paged backfill's channel lane (`SoupChannelDirectoryBackfill`), whose selection
(`...SoupItemFields`) never asked for `outsideMembers`. Their channel records
never held the field, so the Quick Access search rows had no member text and
Cmd+K matched channel names only. In production the flag was on for one
account; hosted dev reads the flag's `dev: true`, so every dev check ran the
streamed lane.

## Fix

The paged channel lane selects outside members too. That lane lists every
channel from the top on every run (`refreshAll`, `restartOnRun`), and its
checkpoint contract leaves out the selection, so devices fill the field on
their next run without a checkpoint change, and search rows re-project as the
records are written.

## How it was found

A report from Cmd+K in production. Production traces showed the paged channel
directory on hundreds of accounts and the streamed sync on one, and the flag's
rollout confirmed it.

## Prevention

`lane-queries.test.ts` checks both channel lanes select outside members.
cache-core's `a_channel_from_the_paged_channel_lane_is_found_by_its_outside_members`
writes a page with the web's own paged document and finds the channel by its
member's company. Both fail without the fix. A field that device search reads
must reach records through both cache-fill paths, and a check of it runs with
the streamed sync flag off as well: hosted dev cannot show the paged path.

## Prior art

- [#8834](https://github.com/macro-inc/macro/pull/8834): a paged backfill lane missing an input left cached records without it.
- [#1168](https://github.com/macro-inc/macro-internal/pull/1168) and [#1157](https://github.com/macro-inc/macro-internal/pull/1157): a lane change reaches only devices that rerun the lane; this lane reruns in full every run, so no checkpoint change is needed.
- [#8162](https://github.com/macro-inc/macro/pull/8162): a flag on in dev and off in production made dev behave differently from production.
