---
pr: 11534
title: "fix(computers): recover transient give-ups and show unhealthy agents"
date: 2026-11-20
area: "computers"
crates:
  - "agent_harness_service"
  - "hosted_runtimes"
  - "sdk"
  - "team_agents"
  - "web"
paths:
  - ".sqlx/query-0f149e577db1f53c26b5096a397471894e081ab88e19621bab083b1dfe36de49.json"
  - ".sqlx/query-11cdbb39d9b32dddbf46f9a684d59c49de95543f4ce304a865641562ab280006.json"
  - ".sqlx/query-2093eb7fc56784873127a5247934bc1fac2487419de4389a2ece381d1dea7746.json"
  - ".sqlx/query-309802bd4a662e1b9c16f299897bc58c48acd5ebda956c3977e2b851ddc6c911.json"
  - ".sqlx/query-4613eedd9f7bbe1675c5792d9fe83494377ceaea2a97b6c7cf9c1904f2441c58.json"
  - ".sqlx/query-a0b5fe1eeb358a4f815567ea631b409635d6b35cdf9648c88517486025b86cb9.json"
  - ".sqlx/query-a7f56010772dc2674ed82378081dddc56c4bda6be1d9d5a789d48aae627bc7d8.json"
  - ".sqlx/query-b5b1172359cda7a1058967b32325fcdafab5bb5a56cfaf0520f58151ea58d2e0.json"
  - ".sqlx/query-c2bc5ee6cd45e3788903e09f0506defe628466a47e40343c0f1307e6151e380a.json"
  - ".sqlx/query-fafc5dd88e9568f90862283196a2822252524fab5c2fe4ee242b77581652eea3.json"
  - "apps/web/src/features/settings/components/team-agent-status.tsx"
  - "apps/web/src/features/settings/components/team-billing-breakdown.tsx"
  - "apps/web/src/features/settings/computers/core/computer-display.test.ts"
  - "apps/web/src/features/settings/computers/core/computer-display.ts"
  - "apps/web/src/features/settings/computers/core/purchase-wait.ts"
  - "apps/web/src/features/settings/computers/core/setup-progress.ts"
  - "apps/web/src/features/settings/core/team-agent-add.test.ts"
  - "apps/web/src/features/settings/core/team-agent-add.ts"
  - "apps/web/src/features/settings/core/team-agent-setup.test.ts"
  - "apps/web/src/features/settings/core/team-agent-setup.ts"
  - "apps/web/src/features/settings/primitives/team-agent-status.ts"
  - "apps/web/src/lib/i18n/locales/en/computers.ts"
  - "apps/web/src/lib/i18n/locales/en/settings-billing.ts"
  - "apps/web/src/lib/i18n/locales/en/team-agents.ts"
  - "apps/web/src/lib/queries/computers/computers.test.ts"
  - "apps/web/src/lib/queries/computers/computers.ts"
  - "apps/web/src/lib/queries/team-agents/team-agents.test.tsx"
  - "apps/web/src/lib/queries/team-agents/team-agents.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/computerStatusKind.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/teamAgentStatus.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/hosted_runtimes/AGENTS.md"
  - "crates/hosted_runtimes/examples/firecracker_fleet_smoke.rs"
  - "crates/hosted_runtimes/src/domain/fakes.rs"
  - "crates/hosted_runtimes/src/domain/lifecycle.rs"
  - "crates/hosted_runtimes/src/domain/lifecycle/test.rs"
  - "crates/hosted_runtimes/src/domain/lifecycle/test/first_start.rs"
  - "crates/hosted_runtimes/src/domain/lifecycle/test/recovery.rs"
  - "crates/hosted_runtimes/src/domain/models.rs"
  - "crates/hosted_runtimes/src/domain/service/test.rs"
  - "crates/hosted_runtimes/src/domain/service/test/status.rs"
  - "crates/hosted_runtimes/src/outbound/docker_fleet/test/enrollment.rs"
  - "crates/hosted_runtimes/src/outbound/firecracker_fleet/test.rs"
  - "crates/hosted_runtimes/src/outbound/pg.rs"
  - "crates/hosted_runtimes/src/outbound/pg/apply.rs"
  - "crates/hosted_runtimes/src/outbound/pg/records.rs"
  - "crates/hosted_runtimes/src/outbound/pg/reservations.rs"
  - "crates/hosted_runtimes/src/outbound/pg/row.rs"
  - "crates/team_agents/AGENTS.md"
  - "crates/team_agents/src/domain/models.rs"
  - "crates/team_agents/src/domain/models/test.rs"
  - "crates/team_agents/src/domain/service.rs"
  - "crates/team_agents/src/domain/service/test.rs"
  - "crates/team_agents/src/outbound/hosted_runtimes_computers.rs"
  - "crates/team_agents/src/outbound/hosted_runtimes_computers/test.rs"
  - "docs/agent-guide/settings.md"
  - "docs/architecture/macro-computers.md"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "services/agent_harness_service/src/computers/default_agent/test.rs"
severity: user-facing
source: backfilled
---

# fix(computers): recover transient give-ups and show unhealthy agents

[#11534](https://github.com/macro-inc/macro/pull/11534), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Macro: MACRO-4877 (https://macro.com/app/task/01a1add7-3b5e-7464-8065-e40aff0deba6)

An agent teammate's status is computed from its computer's lifecycle, and
"failed" meant exactly "the lifecycle gave up" (stopped auto-restarting and
paged). Only a retry left that state, so transient trouble became a lasting
failure:

- An agent that reported online after its 3-minute first-start deadline stayed
  "Needs attention" while it answered.
- A Running computer whose host control plane was briefly unreachable
  (`Failure::Power`), or whose crash loop ended (`KeptCrashing`), stayed failed
  after macrod reconnected. A give-up also cleared `macrod_connected`, which
  hid a live connection.
- After setup, a computer whose macrod dropped still read Ready (agent
  Running), and one that crashed and was restarting read Starting (agent
  Paused). Only owners and admins saw "offline", in the DM banner, which got it
  from the harness list.
- An invited agent read "Needs attention" until its computer was reserved.

## Fix

```
                      sign of life
give-up cause     MacrodConnected   AgentOnline
Power                 recover        recover
KeptCrashing          recover        recover
AgentNotStarted          -           recover
Create, SetupExhausted, AgentUnsupported, HostLost, Payment: retry only

status after first connection:
  Running, macrod connected or missing for 0 checks  -> Ready
  Running, macrod missing for >= 1 check (3 min)     -> Unhealthy
  Running, hibernated                                -> Ready
  Crashed, restart scheduled                         -> Unhealthy
  Booting after a crash (15 min) or a missed check   -> Unhealthy
  Booting after a retry, or a power-on/move with no
  crash in the last 15 min                           -> Starting
  Crashed, gave up                                   -> Failed
```

A give-up stops nothing in the fleet, so a recovered computer goes straight
back to `Running` and its failure and crash count are cleared. The 3-minute
deadline still pages, and a second miss after a retry still releases and
refunds the computer.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/computers/core/computer-display.test.ts`
- `apps/web/src/features/settings/core/team-agent-add.test.ts`
- `apps/web/src/features/settings/core/team-agent-setup.test.ts`
- `apps/web/src/lib/queries/computers/computers.test.ts`
- `apps/web/src/lib/queries/team-agents/team-agents.test.tsx`

## Prior art

_not recorded_
