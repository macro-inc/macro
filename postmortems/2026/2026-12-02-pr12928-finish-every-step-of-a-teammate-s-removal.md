---
pr: 12928
title: "fix(team-agents): finish every step of a teammate's removal"
date: 2026-12-02
area: "team-agents"
crates:
  - "agent_harness_service"
  - "authentication_service"
  - "connectors"
  - "team_agents"
  - "teams"
paths:
  - "crates/connectors/AGENTS.md"
  - "crates/connectors/src/domain/ports.rs"
  - "crates/connectors/src/domain/service.rs"
  - "crates/connectors/src/domain/service/test.rs"
  - "crates/connectors/src/domain/service/test/remove_all.rs"
  - "crates/connectors/src/inbound/axum_router.rs"
  - "crates/connectors/src/inbound/axum_router/test.rs"
  - "crates/connectors/src/inbound/test_support.rs"
  - "crates/connectors/src/outbound/hosted_connections.rs"
  - "crates/connectors/src/outbound/macro_connect/source.rs"
  - "crates/connectors/src/outbound/pipedream/source.rs"
  - "crates/connectors/src/outbound/pipedream/source/test.rs"
  - "crates/team_agents/AGENTS.md"
  - "crates/team_agents/src/domain/ports.rs"
  - "crates/team_agents/src/domain/service.rs"
  - "crates/team_agents/src/domain/service/removal.rs"
  - "crates/team_agents/src/domain/service/test.rs"
  - "crates/team_agents/src/domain/service/test/finish_removal.rs"
  - "crates/team_agents/src/inbound/axum_router.rs"
  - "crates/team_agents/src/inbound/axum_router/test.rs"
  - "crates/teams/src/domain/team_repo.rs"
  - "docs/design/agent-teammates.md"
  - "services/agent_harness_service/AGENTS.md"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/context.rs"
  - "services/authentication_service/src/outbound.rs"
  - "services/authentication_service/src/outbound/agent_connections.rs"
  - "services/authentication_service/src/outbound/agent_connections/test.rs"
  - "services/authentication_service/src/outbound/agent_mailboxes.rs"
  - "services/authentication_service/src/outbound/agent_mailboxes/test.rs"
  - "services/authentication_service/src/outbound/internal_cleanup.rs"
  - "services/authentication_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(team-agents): finish every step of a teammate's removal

[#12928](https://github.com/macro-inc/macro/pull/12928), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

On dev, removed agent teammates were left half done (mac-goz5.46):
- One was still on its team.
- Every one still had its workspace repository.
- Their computers sit in `destroying`.

Nothing could finish them, because the admin route finds a teammate by its seat, and the seat was already gone.

**Diagnosis (read-only, dev):**
- **Computers:** not stuck. None of the five has a pending `hosted_runtime_effect`, so Destroy and RevokeHarness completed. `Phase::Destroying` is the terminal phase of a released computer, and the row keeps that name.
- **Keys and connections:** none left.
- **Repositories:** every one kept its repository. That is what removal did before this PR: it re-issued the token and kept the repository.
- **Membership:** one teammate lost its seat without losing its membership. That happened outside the removal path, which always takes membership before the seat.

## Fix

- **Removal finishes every step except the account.** In order: computer, keys, connections, mailbox, repository (now deleted rather than re-tokened), membership, then the seat last. Each step is idempotent, so a removal that failed part way finishes when run again.
- **The account stays deactivated**, so docs and messages it shared survive.
- **New internal route `DELETE /internal/team_agent_removal/{team_id}/{agent_user_id}`** on authentication_service (`InternalOnly`) runs the same steps for operators, with or without a seat.
  - It refuses an account that isn't an agent's, and an agent seated on another team.
  - Without a seat, it also refuses a team the agent has no computer on, so a mistyped team id releases nothing.
  - With no seat left, the agent's own account is named as the remover.
- **Enrollment skips a released computer.** A computer that redials while it's being removed gets no fresh key or repository token that would outlive the removal.
- **Code layout:** the removal code moved to `domain/service/removal.rs`.
- **Taking back a failed invite** shares the same steps.

Stacked on #12898 (revoke connections on removal).

## How it was found

_not recorded_

## Prevention

- **team_agents:**
  - removal order, now with `repo.delete`;
  - a half-done removal (seat gone) finishes, and a repeat is safe;
  - a seated agent is finished and taken off the team;
  - a person, or an agent of another team, is refused with nothing touched;
  - a seatless agent on a team it has no computer on is refused;
  - a released computer enrolls without its agent.
- **Router:** an owner's credential never reaches the service; the internal key does.

Held for Wolf's review. Do not merge.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
