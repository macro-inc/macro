---
pr: 1521
title: "fix(agent-permissions): wait long enough for a person's first flag read"
date: 2026-12-14
area: "agent-permissions"
crates:
  - "agent_permissions"
  - "document_storage_service"
  - "agent_harness_service"
paths:
  - "crates/ai/code_mode/agent_permissions/outbound/src/flag.rs"
  - "crates/ai/code_mode/agent_permissions/outbound/src/flag/test.rs"
  - "services/agent_harness_service/src/code_mode/permissions.rs"
  - "services/document_storage_service/src/server.rs"
  - "postmortems/2026/2026-12-14-pr1521-wait-long-enough-for-a-person-s-first-flag-read.md"
severity: user-facing
source: written
---

# fix(agent-permissions): wait long enough for a person's first flag read

[#1521](https://github.com/macro-inc/macro-internal/pull/1521).

## Symptom

Settings → Agents → Permissions showed "Couldn't load these permissions"
twice, then loaded. The browser saw a network error on
`GET /agent-permissions/agents/{id}`.

## Root cause

DSS routes `/agent-permissions` requests by the caller's
`enable-agent-permissions` flag (`split_by_flag`). A person's first read on a
replica waits on PostHog, but DSS's shared PostHog client times out at 300 ms,
and a call that opens a new connection to PostHog often takes longer. The
failed read was cached as off for 10 s (`FLAG_FAILURE_TTL`), so the requests
went to the flag-off router, whose bare 404 carries no CORS headers: the
browser reports a network error. With two replicas, each failed once.

## Fix

`FLAG_READ_TIMEOUT` is 2 s (refreshes 3 s), and DSS gives the
agent-permissions flag its own PostHog client with the refresh timeout, so
the flag's own bounds apply instead of the shared 300 ms.

## How it was found

Dev traces of the reported load: the failed requests' spans show
`feature_flags.load` failing with a reqwest timeout, `enabled=false`, and the
404 from route `/dss/{version}/agents/{agent_id}`; the request 20 s later was
on and answered 200.

## Prevention

`a_first_read_on_a_new_posthog_connection_is_waited_for` checks that a first
read answering after 1.2 s is on and cached.

## Prior art

- #561 (2026-12-10): the same DSS 300 ms PostHog timeout turned a slow read
  of the phone rollout flag into "off"; a flag read on an interactive path
  must allow for a slow PostHog call or answer "unknown", not off.
- #983 (2026-12-11): the flag-off router's bare 404 without CORS headers made
  preflights fail; the same answer is what a falsely-off person gets here.
