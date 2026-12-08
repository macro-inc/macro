---
pr: 14174
title: "fix(teammates): a removal a runtime update holds is busy, not a failure"
date: 2026-12-05
area: "teammates"
crates:
  - "team_agents"
  - "hosted_runtimes"
  - "agent_harness_service"
  - "teammates_control"
  - "teammates_admin"
paths:
  - "crates/team_agents/src/outbound/hosted_runtimes_computers.rs"
  - "crates/team_agents/src/domain/models.rs"
  - "crates/team_agents/src/inbound/axum_router.rs"
  - "crates/hosted_runtimes/src/domain/models.rs"
  - "services/agent_harness_service/src/agent_removals.rs"
  - "crates/teammates_control/src/domain/error.rs"
  - "crates/teammates_control/src/outbound/agents.rs"
  - "tooling/teammates_admin/src/cli.rs"
severity: user-facing
source: written
---

# fix(teammates): a removal a runtime update holds is busy, not a failure

[#14174](https://github.com/macro-inc/macro/pull/14174), merged 2026-12-05.

## Symptom

`teammates_admin --env dev agents remove <computer> --reason recreate` exited
8 (`upstream`) for a computer a runtime update was holding. Removing the same
agent from Members answered 500.

## Root cause

hosted_runtimes refuses to release a computer while a runtime update or its
recovery holds it (`Rejected::RuntimeUpdateInProgress`). `released` in
`team_agents/src/outbound/hosted_runtimes_computers.rs` handled only an
already released computer and a purchase still confirming. Every other error,
this refusal included, became `TeamAgentError::internal`, so the route
answered 500. The harness's removal client turned any status other than 404
into `Internal`, and teammates_control reported that as `upstream`.

## Fix

`released` maps `RuntimeUpdateInProgress` to a new
`TeamAgentError::ComputerBusy`. The route answers it with 409 and the code
`computer_busy`, added to `PurchaseRefusalCode`. The harness client reads a
409 with that code back as `ComputerBusy`. teammates_control maps it to a new
`AdminError::Busy` (409 at `/internal/admin`), and the CLI exits 11 for it.
Nothing was released before the refusal, because releasing the computer is a
removal's first step, so running the command again later starts clean.

## How it was found

An operator recreate on dev. The `teammates.admin` span showed the removal
failing upstream, and the authentication_service trace ended at
`request_release` with `RuntimeUpdateInProgress`.

## Prevention

Tests cover each hop: `released` returns `ComputerBusy`, the route answers 409
`computer_busy`, the harness client maps that body back, teammates_control
maps it to `busy` with 409, and the CLI exits 11. The harness test runs the
real client's status mapping, not a fake `AgentRemovals`. That was the gap
#14154 left.

## Prior art

- #14154: the same removal path exited 8 (`upstream`) because of the wrong
  key. Its tests used a fake `AgentRemovals`, so the real client's status
  mapping was never exercised.
- #10283: added `PurchaseConfirming`, the 409 `released` already returns for
  a purchase still confirming. This fix follows it.
- #12201: added `Rejected::RuntimeUpdateInProgress`. The callers that release
  a computer didn't get a typed outcome for it.
