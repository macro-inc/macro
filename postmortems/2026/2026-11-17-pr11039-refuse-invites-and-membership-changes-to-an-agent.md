---
pr: 11039
title: "fix(teams): refuse invites and membership changes to an agent's program"
date: 2026-11-17
area: "teams"
crates:
  - "sdk"
  - "teams"
paths:
  - "crates/teams/AGENTS.md"
  - "crates/teams/src/inbound/axum_router.rs"
  - "crates/teams/src/inbound/axum_router/test.rs"
  - "packages/sdk/README.md"
  - "packages/sdk/src/entities/teams/team.ts"
severity: user-facing
source: backfilled
---

# fix(teams): refuse invites and membership changes to an agent's program

[#11039](https://github.com/macro-inc/macro/pull/11039), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

A code-mode program acting as a team member could grant other accounts access to the team's content. It could:
- invite outsiders;
- mint a lasting join link;
- change members' roles, plans or CRM access;
- change the team's default share scope;
- open the team to a whole email domain.

## Fix

- A route layer refuses, with 403:
  - a credential signed for an agent or a routine run, or a request with the code-mode header (`macro_authorization::is_program_run`);
  - a bot acting for a member.
- It covers these routes:
  - `POST /invite` and `POST /invite-link`
  - `PATCH /` (name, roles, CRM access, default share scope)
  - `PATCH /members/{id}/plan`
  - the auto-join-domain and non-admin-invite toggles
- The message points the user to Settings, Team.
- A credential that does not verify is rejected by the layer, so a failed check cannot let the request through.
- A person's session, and an agent account using its own API key, are unaffected. Reading or deleting the join link is unchanged.
- The SDK doc comments for `Team.invite` and `Team.setMemberCrmAccess` state the refusal in their first sentence, which the code-mode index shows. The SDK README and the crate's `AGENTS.md` are updated to match.

Red/green: `a_program_cannot_invite_or_change_who_is_on_the_team` failed on main, where a program's invite went through. It passes now. All 29 teams router tests pass, and a new test shows reading the join link stays open and that a request with no credential gets 401.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
