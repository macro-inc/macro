---
pr: 14277
title: "fix(email_e2e): list three agent mailbox routes and send the address IMAP connect now needs"
date: 2026-12-06
area: "email"
crates:
  - "email_e2e"
paths:
  - "crates/email_e2e/coverage/entrypoints.tsv"
  - "crates/email_e2e/coverage/functions.toml"
  - "crates/email_e2e/coverage/waivers.toml"
  - "crates/email_e2e/src/imap.rs"
  - "crates/email_e2e/tests/imap.rs"
  - "postmortems/2026/2026-12-06-pr14277-list-three-agent-mailbox-routes-and-send-the-imap-address.md"
severity: ci
source: written
---

# fix(email_e2e): list three agent mailbox routes and send the address IMAP connect now needs

[#14277](https://github.com/macro-inc/macro/pull/14277), opened 2026-12-06.

## Symptom

`Email end-to-end` failed on every push to `main` that ran it from #13437's
merge at 2026-12-05 21:53 UTC (the run before, 47571107662 on `e9041681896`,
passed):

- The coverage job's `list --check` step: the entry point list lacked two
  agent mailbox routes, and three from 23:25 UTC.
- From `64170e90c7f` (#14190, 23:00 UTC) on, all three IMAP scenarios, one
  in each shard: discover answered `415: Expected request with Content-Type:
  application/json` and connect `422: missing field emailAddress`.

## Root cause

Two independent changes, each checked only by this main-only suite:

- #13437 added `POST /email/agent-mailbox/me/snapshots` and
  `GET /email/agent-mailbox/snapshots/{snapshotId}`, and #13926 added
  `POST /email/agent-mailbox/expectations`, without regenerating
  `crates/email_e2e/coverage/entrypoints.tsv` or giving the routes a line in
  `functions.toml` and `waivers.toml`.
- #14190 let a user connect an IMAP inbox at any address: discover now takes
  `{ emailAddress }` as a JSON body and connect requires `emailAddress`. The
  product's contract change is intended (its web client, SDK and OpenAPI
  moved with it); the e2e harness still sent discover with no body and connect
  without the address.

## Fix

- The three routes get the `[plumbing]` line and `[[entry_point]]` waiver the
  other agent mailbox routes have: an agent teammate's mailbox at the mail
  vendor is not a function of a user's inbox, the stack starts no double of
  the vendor, and `crates/agent_mailbox` tests the routes, the snapshot service
  and its store. The list is regenerated.
- The harness sends the user's address as `emailAddress` with discover and
  with every connect request, the address each scenario connected before.

## How it was found

The main failure alert for the suite; the failed jobs' logs named both
errors.

## Prevention

None added here. Both breaks pass every check a pull request runs: `list
--check` is static and could run in pull request CI, and the IMAP scenarios
need the suite's stack and the IMAP lab, which only `main` runs.

## Prior art

- [#13623](https://github.com/macro-inc/macro/pull/13623) postmortems/2026/2026-12-04-pr13623-list-the-agent-mailbox-s-new-routes-in-the-e2e-coverage.md: ten agent mailbox routes left the list stale two days earlier; the same plumbing lines and waivers.
- [#11758](https://github.com/macro-inc/macro/pull/11758) postmortems/2026/2026-11-21-pr11758-list-the-outlook-webhook-s-cases-for-email-e2e.md: an email_service change left the entry point list stale and the coverage job failed on main.
- [#11205](https://github.com/macro-inc/macro/pull/11205) postmortems/2026/2026-11-18-pr11205-give-the-focus-worker-s-owners-the-focus-flag.md: a product change added a requirement the main-only harness did not meet.
- Pattern: both breaks pass every check a pull request runs and fail only in a suite that runs on `main`.
