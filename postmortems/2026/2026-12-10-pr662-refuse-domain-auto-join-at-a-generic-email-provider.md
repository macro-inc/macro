---
pr: 662
title: "fix(teams): refuse domain auto-join at a generic email provider"
date: 2026-12-10
area: "teams"
crates:
  - "generic_email_domains"
  - "teams_core"
  - "teams_outbound"
paths:
  - "crates/accounts/teams/core/src/team_repo.rs"
  - "crates/accounts/teams/core/src/team_service.rs"
  - "crates/accounts/teams/core/src/team_service/test.rs"
  - "crates/accounts/teams/outbound/src/team_repo.rs"
  - "crates/email/generic_email_domains/src/lib.rs"
  - "crates/email/generic_email_domains/src/test.rs"
  - "postmortems/2026/2026-12-10-pr662-refuse-domain-auto-join-at-a-generic-email-provider.md"
severity: user-facing
source: written
---

# fix(teams): refuse domain auto-join at a generic email provider

[#662](https://github.com/macro-inc/macro-internal/pull/662).

## Symptom

A new account at a public mail provider was added to an unrelated team whose
auto-join domain was that provider's domain.

## Root cause

`GENERIC_EMAIL_DOMAINS` held about 60 providers, and only claiming a domain
(team creation, the toggle) checked it. Team creation turns auto-join on by
default for the owner's domain, so owners at unlisted providers stored those
providers as their team's domain. `try_join_team_by_domain` then matched any
joiner at that domain, with no check of its own.

## Fix

`try_join_team_by_domain` refuses a joiner whose domain is generic before it
looks up a team, whatever a team stored. The list grows to about 500 entries:
the CRM's consumer, disposable and alias-forwarder providers, regional
Microsoft, Yahoo and AOL domains, ISP and carrier mailboxes, and privacy
providers. The join and lookup spans no longer record the joiner's email.

## How it was found

A review of stored team auto-join domains.

## Prevention

`try_join_team_by_domain_never_joins_a_generic_email_domain` covers a team
that stored a generic domain and checks the team lookup never runs; the
list's tests cover regional and privacy providers and reject duplicates.

## Prior art

- [#11117](https://github.com/macro-inc/macro/pull/11117)
  `postmortems/2026/2026-11-17-pr11117-treat-the-apple-hide-my-email-relay-as-a-generic.md`:
  the same gap (a provider missing from the list); listing it stopped only new
  claims, not teams that had already stored it.
- [#8836](https://github.com/macro-inc/macro/pull/8836)
  `postmortems/2026/2026-11-02-pr8836-allow-a-misclassified-business-domain.md`:
  a company domain listed as a provider broke company features; new entries
  here exclude providers' own staff domains (e.g. `duckduckgo.com`).
- [#11303](https://github.com/macro-inc/macro/pull/11303)
  `postmortems/2026/2026-11-18-pr11303-join-a-domain-team-and-count-a-referral-once-the.md`:
  moved the domain join to the first code redemption, the path this guard
  now covers.
