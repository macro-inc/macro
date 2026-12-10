---
pr: 508
title: "fix(crm): leave own-domain threads out of a teammate's Team email lists"
date: 2026-12-10
area: "crm"
crates:
  - "email"
  - "docs"
paths:
  - "crates/email/email/fixtures/email_crm_hidden_contacts.sql"
  - "crates/email/email/outbound/src/email_pg_repo/dynamic/query/hidden_veto.rs"
  - "crates/email/email/outbound/src/email_pg_repo/dynamic/query/hidden_veto/passes.sql"
  - "crates/email/email/outbound/src/email_pg_repo/test/crm_team_read/hidden.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "postmortems/2026/2026-12-10-pr508-leave-own-domain-threads-out-of-a-teammates-team-email-lists.md"
severity: user-facing
source: written
---

# fix(crm): leave own-domain threads out of a teammate's Team email lists

[#508](https://github.com/macro-inc/macro-internal/pull/508).

## Symptom

A CRM person at the team's own email domain showed "Couldn't load this list."
on their Emails tab (Team), and so did a company whose only match was a
teammate's internal thread with an unsent reply to one of its people.

## Root cause

The Team read restates direct thread access in `hidden_veto` so it lists only
threads the reader can open, but it restated only the opt-out veto, not the
need for a participant outside the reader's domain. It listed a teammate's
internal threads; the GraphQL thread fields then refused each one, and one
refused row fails the whole list.

## Fix

`hidden_veto/passes.sql` also requires, for threads outside the reader's own
inboxes, a message that isn't a draft naming someone outside the reader's
domain, which is the rule direct access applies (drafts left out as of
[#495](https://github.com/macro-inc/macro-internal/pull/495)). The reader's
domain is a materialized CTE beside the vetoed addresses.

## How it was found

Seen while verifying CRM email on dev: an own-domain person's Emails tab
failed to load.

## Prevention

`a_teammate_lists_no_thread_only_the_teams_own_domain_writes` reads an
own-domain contact's and a company's Team lists in every sort, page size and
read path for the owner, an admin and a member; it fails without the fix.

## Prior art

- [#12509](https://github.com/macro-inc/macro/pull/12509) (`postmortems/2026/2026-12-01-pr12509-scope-batch-and-narrow-the-backend-crm-email-reads.md`): added `hidden_veto` so Team lists match thread access for hidden and sync-off contacts; every access rule needs its restatement there and a case in `crm_team_read/hidden.rs`.
- [#495](https://github.com/macro-inc/macro-internal/pull/495) (`postmortems/2026/2026-12-10-pr495-stop-unsent-drafts-from-sharing-internal-threads-with-the-team.md`): the same outside-participant rule drifted on drafts between access and the privacy function.
- [#11463](https://github.com/macro-inc/macro/pull/11463) (`postmortems/2026/2026-11-19-pr11463-keep-team-eligibility-in-one-snapshot.md`): the selected read shares one non-draft participant set between its checks; this veto runs in its own fence and in the general read, so it keeps its own per-thread scan.
- [#13649](https://github.com/macro-inc/macro/pull/13649) (`postmortems/2026/2026-12-04-pr13649-say-why-a-records-emails-are-hidden-instead-of-failing-to-load.md`): another refusal that failed a record's whole Emails list; listing and access have to agree before rows reach GraphQL.
