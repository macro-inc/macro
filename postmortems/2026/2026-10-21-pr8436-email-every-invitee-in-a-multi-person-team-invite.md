---
pr: 8436
title: "fix(invites): email every invitee in a multi-person team invite"
date: 2026-10-21
area: "invites"
crates:
  - "invite_email"
  - "teams"
paths:
  - "crates/invite_email/src/lib.rs"
  - "crates/invite_email/src/test.rs"
  - "crates/teams/src/domain/model.rs"
  - "crates/teams/src/domain/team_service.rs"
  - "crates/teams/src/domain/team_service/test.rs"
  - "crates/teams/src/inbound/axum_router.rs"
severity: user-facing
source: backfilled
---

# fix(invites): email every invitee in a multi-person team invite

[#8436](https://github.com/macro-inc/macro/pull/8436), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

When several people were invited to a team at once, only the first one got an email. The others showed as invited in the app but never heard about it. The data matches: 2 of 127 second-or-later invites were accepted, against 50 of 258 single invites.

## Fix

- **Every invitee gets an email.** The invite email rate limit (`crates/invite_email`) was keyed by team and inviter with no recipient, at one email per 48h, so each inviter's later invites in that window were dropped by notification egress. It is now keyed per invite, so each recipient gets their email and a resend of the same invite is still limited. Regression test included.
- **New invites are capped at 50 per team per rolling day** (`crates/teams` team service). The old key was accidentally the only limit on invite email volume, and an invite request takes any number of addresses from any team, including free ones. Past the cap the request returns 400 ("too many invites today; try again tomorrow") and nothing is saved or sent. Enterprise teams are exempt. Uses the existing `get_team_invites` query and `TooManyEmails` error, so no new SQL. Regression test included.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
