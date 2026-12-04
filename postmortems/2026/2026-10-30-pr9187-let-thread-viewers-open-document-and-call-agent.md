---
pr: 9187
title: "fix(soup): let thread viewers open document and call agent sessions"
date: 2026-10-30
area: "soup"
crates:
  - "soup"
paths:
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/outbound/pg_soup_repo/agent_session.rs"
  - "crates/soup/src/outbound/pg_soup_repo/agent_session/test.rs"
severity: user-facing
source: enriched
---

# fix(soup): let thread viewers open document and call agent sessions

[#9187](https://github.com/macro-inc/macro/pull/9187), merged 2026-10-30.

## Symptom

A document or call thread viewer could see an agent session chip but get an access error when opening the session.

## Root cause

The GraphQL session lookup in Soup checked only explicit session grants, whereas the REST access check also inherited access from the live thread's parent.

## Fix

`pg_soup_repo/agent_session.rs` checks the parent document or call grant for queries naming a specific session. Broad feeds still use session grants.

## How it was found

_not recorded_

## Prevention

`crates/soup/src/outbound/pg_soup_repo/agent_session/test.rs` covers access through a thread parent.

## Prior art

None found.
