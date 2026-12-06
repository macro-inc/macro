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
source: enriched
---

# fix(invites): email every invitee in a multi-person team invite

[#8436](https://github.com/macro-inc/macro/pull/8436), merged 2026-10-21.

## Symptom

When several people were invited to a team at once, the first received an email and others could stay invited without receiving one.

## Root cause

The invite email rate-limit key in `crates/invite_email/src/lib.rs` grouped by team and inviter, causing separate recipients to share one allowance.

## Fix

Key the notification limit by team invite ID so separate invites deliver independently and repeated delivery of one invite stays limited. Add a daily cap on new non-enterprise invites in `teams/src/domain/team_service.rs`.

## How it was found

_not recorded_

## Prevention

`invite_email/src/test.rs` checks distinct rate-limit keys per invite. `teams/src/domain/team_service/test.rs` covers the daily invite cap.

## Prior art

None found.
