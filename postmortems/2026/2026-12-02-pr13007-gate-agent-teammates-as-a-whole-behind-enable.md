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
source: enriched
---

# fix(teammates): gate agent teammates as a whole behind enable-agent-teammates

[#13007](https://github.com/macro-inc/macro/pull/13007), merged 2026-12-02.

## Symptom

Some agent teammate surfaces remained reachable when the teammate rollout was off.

## Root cause

Backend and web entry points applied the feature flag inconsistently, and the agent vault used a separate flag.

## Fix

The online, mailbox, and vault paths apply the teammate creator's rollout, with the vault also requiring the Passwords flag. Web screen and notification entry points check the teammate flag before offering their actions.

## How it was found

An audit found teammate entry points that did not consult the rollout.

## Prevention

`agent_mailbox/src/domain/service/test.rs`, `team_agents/src/domain/service/test.rs`, and `passwords/src/outbound/availability/test.rs` cover backend rollout behavior.

## Prior art

- [#10773](https://github.com/macro-inc/macro/pull/10773): Set the creator as the identity used for teammate rollout.
