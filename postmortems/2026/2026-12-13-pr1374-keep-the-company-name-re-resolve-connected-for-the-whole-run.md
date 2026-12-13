---
pr: 1374
title: "fix(crm): keep the company name re-resolve connected for the whole run"
date: 2026-12-13
area: "crm"
crates:
  - "crm_cli"
paths:
  - "crates/databases/crm/cli/AGENTS.md"
  - "crates/databases/crm/cli/src/bin/crm_reresolve_company_names/outbound.rs"
  - "crates/databases/crm/cli/src/bin/crm_reresolve_company_names/outbound/test.rs"
  - "docs/runbooks/crm-company-name-reresolve.md"
  - "postmortems/2026/2026-12-13-pr1374-keep-the-company-name-re-resolve-connected-for-the-whole-run.md"
severity: internal
source: written
---

# fix(crm): keep the company name re-resolve connected for the whole run

[#1374](https://github.com/macro-inc/macro-internal/pull/1374).

## Symptom

Every dry run of the company name re-resolve CLI through a Session Manager
port forward stopped 32 to 33 minutes in with `PoolTimedOut` and exit 1, 30 s
after its last saved page. Resuming with `--after` lost no rows, but a full
run needed a resume every half hour.

## Root cause

`outbound::connect` built its pool from `PgPoolOptions::new()` with only the
connection counts set, so sqlx 0.8's defaults applied: a connection 30
minutes old is closed when it is returned (or by the maintenance task, as is
one idle for 10 minutes), and the pool opens another. Through the port
forward that new connection did not open within the 30 s acquire timeout,
while a new process could connect a minute later.

## Fix

The pool turns off `max_lifetime` and `idle_timeout`, so a run keeps its
connections until it ends, and names its 30 s acquire timeout. The runbook
says what happens when a connection fails, how long an execute takes, and how
to rerun one that stops part way.

## How it was found

The first full production dry run (read replica only) stopped six times, each
1,923 to 1,970 s after its part started: sqlx's 30-minute lifetime, plus a
page or two, plus the 30 s acquire timeout.

## Prevention

`the_pool_never_retires_a_connection_for_its_age_or_idleness` checks the pool
`connect` builds and fails on sqlx's defaults. The CLI's AGENTS.md records
why the pool keeps its connections. Other operator CLIs still use the
defaults; the PR lists them as a follow-up.

## Prior art

None found: no earlier postmortem or PR covers pool lifetimes or acquire
timeouts.

- [#739](https://github.com/macro-inc/macro-internal/pull/739): added
  `--tunnel-port` to the shown-inline backfill; its pool keeps the defaults.
- [#1335](https://github.com/macro-inc/macro-internal/pull/1335): introduced
  this CLI and its `connect` with the defaults.
