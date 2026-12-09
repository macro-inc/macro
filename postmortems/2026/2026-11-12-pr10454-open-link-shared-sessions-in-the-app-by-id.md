---
pr: 10454
title: "fix(agents): open link-shared sessions in the app by id"
date: 2026-11-12
area: "agents"
crates:
  - "soup"
paths:
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/outbound/pg_soup_repo/agent_session.rs"
  - "crates/soup/src/outbound/pg_soup_repo/agent_session/test.rs"
severity: user-facing
source: enriched
---

# fix(agents): open link-shared sessions in the app by id

[#10454](https://github.com/macro-inc/macro/pull/10454), merged 2026-11-12.

## Symptom

A signed-in user opening a public or team agent session link could see an access error even though the session's REST read succeeded.

## Root cause

The named-ID Soup lookup used by GraphQL log hydration checked entity grants and thread access but omitted link-share policy.

## Fix

In `soup/src/outbound/pg_soup_repo/agent_session.rs`, named-session reads apply link sharing under the same eligibility rules as REST. Broad lists continue to use session grants.

## How it was found

_not recorded_

## Prevention

`agent_session/test.rs` covers named public and team links separately from list visibility.

## Prior art

- [#9187](https://github.com/macro-inc/macro/pull/9187): Added inherited thread-view access to the same session hydration path.
