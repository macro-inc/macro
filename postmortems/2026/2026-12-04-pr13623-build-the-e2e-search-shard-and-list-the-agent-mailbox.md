---
pr: 13623
title: "fix(email): build the e2e search shard and list the agent mailbox routes"
date: 2026-12-04
area: "email"
crates:
  - "ai_billing"
  - "email_e2e"
paths:
  - "crates/ai_billing/src/composition.rs"
  - "crates/email_e2e/coverage/entrypoints.tsv"
  - "crates/email_e2e/coverage/functions.toml"
  - "crates/email_e2e/coverage/waivers.toml"
severity: ci
source: written
---

# fix(email): build the e2e search shard and list the agent mailbox routes

[#13623](https://github.com/macro-inc/macro/pull/13623), opened 2026-12-04.

## Symptom

`Email end-to-end` failed on every push to `main` that ran it from
2026-12-02 23:27 UTC.
The coverage job failed its `list --check` step from the first red run, and
from 2026-12-03 06:30 UTC the search shard also stopped at "build the
services" with `unused import: AiStandingReader`, so no search scenario ran.

## Root cause

Two independent changes, each checked only by this main-only suite:

- #12968, #13190, #13120 and #13254 added eight agent mailbox routes to
  email_service without regenerating `crates/email_e2e/coverage/entrypoints.tsv`,
  which the coverage job compares with the code before it reports.
- #13183 imported `AiStandingReader` at the top of
  `crates/ai_billing/src/composition.rs` for `pg_standing_reader`, which is
  gated on the `pg-admission` feature. The search shard builds
  `search_processing_service` on its own, where `ai_billing` has no
  `pg-admission`, so the import was unused and `-Dwarnings` failed the build.
  Workspace builds and lints enable the feature and pass.

## Fix

`composition.rs` names the trait by path in the one gated signature instead
of importing it. The entry point list is regenerated, and the eight routes get
the `[plumbing]` line and `[[entry_point]]` waiver the earlier agent mailbox
routes have: an agent teammate's mailbox at the mail vendor is not a function
of a user's inbox, and the stack starts no double of the vendor.

## How it was found

The main failure alert for the suite; the failed jobs' logs named both
errors.

## Prevention

None added here. Both checks run only in the email suite on `main`: `list
--check` is static and could run in pull request CI, and in this workflow
only the search shard's lone `search_processing_service` build compiles
`ai_billing` without `pg-admission`.

## Prior art

- [#11758](https://github.com/macro-inc/macro/pull/11758) postmortems/2026/2026-11-21-pr11758-list-the-outlook-webhook-s-cases-for-email-e2e.md: an email_service change left the entry point list stale and the coverage job failed on main; the list is regenerated in the change that adds a route.
- [#12777](https://github.com/macro-inc/macro/pull/12777): recorded the first agent mailbox routes with `[plumbing]` lines and waivers; the new routes follow it.
- [#8748](https://github.com/macro-inc/macro/pull/8748) postmortems/2026/2026-10-24-pr8748-gate-domain-helpers-on-the-feature-their-callers.md: code used only under a feature failed `-Dwarnings` in a build without it; lint the reduced feature set a dependent builds.
- Pattern: both breaks pass every check a pull request runs and fail only in a suite that runs on `main`.
