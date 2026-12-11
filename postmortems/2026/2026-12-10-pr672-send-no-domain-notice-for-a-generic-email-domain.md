---
pr: 672
title: "fix(teams): send no domain notice for a generic email domain"
date: 2026-12-10
area: "teams"
crates:
  - "teams"
paths:
  - "crates/accounts/teams/core/src/domain_notice.rs"
  - "crates/accounts/teams/core/src/domain_notice/test.rs"
  - "postmortems/2026/2026-12-10-pr672-send-no-domain-notice-for-a-generic-email-domain.md"
severity: user-facing
source: written
---

# fix(teams): send no domain notice for a generic email domain

[#672](https://github.com/macro-inc/macro-internal/pull/672).

## Symptom

A team admin whose team stored a generic email provider as its auto-join
domain could send the domain notice, which emailed up to the per-team cap of
the admin's contacts at that provider that a colleague had created a team.

## Root cause

The generic provider list was checked only when a domain was claimed. A team
that claimed a provider before it was listed kept the domain, and
`DomainNoticeServiceImpl::send_domain_notice` picked candidates by the admin's
domain while the claim in `join_announcement_repo.rs` matched them against the
stored `auto_join_domain`; neither checked the list.

## Fix

`send_domain_notice` returns an empty report before reading contacts when the
admin's domain is a generic provider. Candidates must share both the admin's
domain and the stored domain, so checking the admin's domain covers every team,
whatever it stored. The span records `generic_domain`, never an address.

## How it was found

Code reading while making domain auto-join refuse generic providers at join
time.

## Prevention

`domain_notice/test.rs` checks that admins at several generic providers,
including mixed-case and regional domains, announce to no one.

## Prior art

- #8836 (allow a misclassified business domain): the generic list is shared by
  several consumers, so a change to it affects each one.
- #11117 (treat a relay domain as generic): listing a provider stopped new
  claims but not domains already stored.
- #662 (refuse domain auto-join at a generic provider): makes
  `try_join_team_by_domain` refuse a generic domain at join time for the
  same stale stored domains.
