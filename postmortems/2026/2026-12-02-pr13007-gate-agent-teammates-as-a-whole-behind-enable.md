---
pr: 13007
title: "fix(teammates): gate agent teammates as a whole behind enable-agent-teammates"
date: 2026-12-02
area: "teammates"
crates:
  - "agent_mailbox"
  - "email_service"
  - "feature_flags"
  - "passwords"
  - "starter-agent"
  - "team_agents"
  - "web"
paths:
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "apps/web/src/features/agent-screen/dm-screen-button.test.tsx"
  - "apps/web/src/features/agent-screen/screen-user-action.ts"
  - "apps/web/src/features/notifications/computer-setup-toast.test.ts"
  - "apps/web/src/features/notifications/computer-setup-toast.ts"
  - "apps/web/src/features/notifications/notification-navigation.ts"
  - "apps/web/src/features/notifications/tests/team-agent-ready-navigation.test.ts"
  - "apps/web/src/features/passwords/route-views.tsx"
  - "crates/agent_mailbox/AGENTS.md"
  - "crates/agent_mailbox/Cargo.toml"
  - "crates/agent_mailbox/src/domain/ports.rs"
  - "crates/agent_mailbox/src/domain/service.rs"
  - "crates/agent_mailbox/src/domain/service/test.rs"
  - "crates/agent_mailbox/src/outbound.rs"
  - "crates/agent_mailbox/src/outbound/rollout.rs"
  - "crates/agent_mailbox/tests/end_to_end.rs"
  - "crates/feature_flags/AGENTS.md"
  - "crates/passwords/AGENTS.md"
  - "crates/passwords/Cargo.toml"
  - "crates/passwords/src/outbound/availability.rs"
  - "crates/passwords/src/outbound/availability/test.rs"
  - "crates/team_agents/src/domain/service.rs"
  - "crates/team_agents/src/domain/service/test.rs"
  - "docs/design/agent-teammates.md"
  - "packages/starter-agent/README.md"
  - "services/email_service/Cargo.toml"
  - "services/email_service/src/composition/agent_mailboxes.rs"
  - "services/email_service/src/outlook_flags.rs"
  - "services/email_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(teammates): gate agent teammates as a whole behind enable-agent-teammates

[#13007](https://github.com/macro-inc/macro/pull/13007), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Agent teammates should sit behind one product flag, `enable-agent-teammates`, as a whole (no sub-flags). Most entry points already checked it. An audit found teammate surfaces that ignored it: with the flag off, a teammate that still ran could report itself online and notify its inviter, use its mailbox and vault, and the web still showed its Screen action, setup toasts and Passwords access requests.

## Fix

Backend (each follows the agent's creator, through `agent_credentials::rollout`, failing closed):
- `POST /team_agents/me/online` refuses with the rollout off, before any computer hand-off, ready notice or stamp.
- Agent mailbox: a `TeammatesRollout` port (`CreatorRollout` adapter) gates every agent route; off answers `not_an_agent`. Release is never gated. `email_service` wires it with its PostHog client.
- Agent vault: `agent_vault()` is `enable-agent-teammates` and `enable-passwords-v1` (the Passwords product flag, which still gates people) on the responsible human. The separate `enable-agent-vault` flag is retired; it never existed in PostHog, so this turns the agent vault on wherever teammates and Passwords are both on.

Web (reactive reads; loading reads as off):
- DM and member-card Screen action (`useAgentScreenHarnessId`).
- Passwords: agent access requests are only fetched and shown with the flag on.
- Setup toast for an agent notice shows nothing with the flag off; its inbox row opens the computer like any other.

Docs: the design doc's Flags section lists every gated surface; passwords, agent_mailbox and feature_flags guides updated.

Unchanged on purpose: removal (billing must stop), the generic Macro computer and its screen route, the `isAgent` badge (also SDK agents), ordinary DMs, and general agents.

## How it was found

_not recorded_

## Prevention

- `cargo test -p agent_mailbox --all-features`, `-p team_agents`, `-p passwords`: new tests for the off paths.
- `apps/web`: `bun run check`; vitest for agent-screen, notifications and passwords, including the new flag-off cases.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
