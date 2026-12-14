---
pr: 1543
title: "fix(search): find a channel's outside members by the people a term names"
date: 2026-12-14
area: "search"
crates:
  - "channels"
  - "macro_db_client"
  - "name_search"
  - "search_service"
paths:
  - ".sqlx/query-75af2c6b47317ca80739322d16db9c3ac1702495442c3cccdaec7751f1c5a6a2.json"
  - ".sqlx/query-fbba0577623f5d301e64949b9db6cda0f1e0c0da6361ec6f8f92a8657c726f22.json"
  - "crates/comms/channels/core/src/channel_names.rs"
  - "crates/comms/channels/outbound/AGENTS.md"
  - "crates/comms/channels/outbound/src/channel_name.rs"
  - "crates/comms/channels/outbound/src/channel_name/match_channel_names.sql"
  - "crates/comms/channels/outbound/src/channel_name/test.rs"
  - "crates/macro_db/macro_db_client/migrations/20261214220317_user_address_parts_trgm_index.sql"
  - "crates/macro_db/macro_db_client/migrations/20261214220318_macro_user_info_name_trgm_index.sql"
  - "crates/search/name_search/src/channel.rs"
  - "crates/search/search_service/outbound/src/operator_names.rs"
  - "docs/agent-guide/search.md"
  - "postmortems/2026/2026-12-14-pr1543-find-a-channels-outside-members-by-the-people-a-term-names.md"
severity: user-facing
source: written
---

# fix(search): find a channel's outside members by the people a term names

[#1543](https://github.com/macro-inc/macro-internal/pull/1543).

## Symptom

After [#1170](https://github.com/macro-inc/macro-internal/pull/1170) made channel name search match a named channel's outside members, searches by people in tens of thousands of channels took several times longer (the statement's p99 went from about 0.3 s to 2.2 s). Concurrent searches by one such person, as an agent sends them, ran past the statement's 5 s timeout, and the search then returned without channels.

## Root cause

For every named channel of the viewer's whose name missed a term, `match_channel_names.sql` listed up to 20 outside members and read each one's profile name by key. The work grew with the viewer's channel count, not with matches: a word matching nobody read every named channel's members and names, about 3.5 times the buffers the statement read before #1170.

## Fix

Two trigram indexes, on the address parts of `"User"` ids and on `macro_user_info` names. For a viewer in 500 or more channels, a term first finds the people it can name through them, with the outside-member exclusions applied to each person, and lists their memberships by key into a hashed set. Only the channels in it run the unchanged outsider probe for that term. Terms a trigram cannot narrow (no three letters or digits in a row) and terms naming more than 5,000 memberships still probe every channel, after the other terms. Members without a `"User"` row (deleted accounts) no longer match by address for such viewers. The `in:#` lookup, which keeps only channels whose shown name is the typed name, now leaves outside members off: its pattern never narrows by trigram, and an outside member can never make that name.

## How it was found

Production traces after the release: `match_channel_names` spans recorded a probe of each of the viewer's channels and a name read for most of them, and the timed-out searches each ran alongside two or three others for the same viewer.

## Prevention

The plan test now runs at the production threshold and requires that a word naming nobody reads no channel's outside members, and that the candidates are read once (hashed) under custom and generic plans. Every search test runs both ways, probing every channel and finding people first, and requires the same matches. Further tests cover a term over the cap whose crowd fills the candidates before the matching name is read, exact terms through each candidate branch, outside members left off, and a member without an account. The plan test models `in:#` with the pattern it really sends.

## Prior art

- [#11108](https://github.com/macro-inc/macro/pull/11108): the earlier rewrite of this statement keyed every lookup behind `OFFSET 0` fences after a generic plan took seconds; the new candidate step keeps that shape, and its plan test now covers it.
- [#1679](https://github.com/macro-inc/macro/pull/1679): email contact search found matching contacts first and then their threads, instead of probing a trigram index per thread; the same matches-first shape.
- [#11704](https://github.com/macro-inc/macro/pull/11704), [#14849](https://github.com/macro-inc/macro/pull/14849): trigram probes and GIN estimates misled generic plans; here a literal cap keeps the candidate estimate small enough to hash, which the plan test checks.
- [#1147](https://github.com/macro-inc/macro-internal/pull/1147): concurrent identical people searches by an agent queued behind each other to the timeout; channel name searches show the same pattern, left as is here.
