---
pr: 13039
title: "fix(agent-teammates): trace the rollout check and document what #13007 gated"
date: 2026-12-02
area: "agent-teammates"
crates:
  - "agent_credentials"
  - "agent_mailbox"
  - "email_service"
paths:
  - "crates/agent_credentials/AGENTS.md"
  - "crates/agent_credentials/src/rollout.rs"
  - "crates/agent_mailbox/src/domain/service.rs"
  - "docs/agent-guide/agent-screen.md"
  - "docs/agent-guide/notifications.md"
  - "docs/agent-guide/passwords.md"
  - "docs/design/agent-mailboxes.md"
  - "services/email_service/AGENTS.md"
severity: user-facing
source: backfilled
---

# fix(agent-teammates): trace the rollout check and document what #13007 gated

[#13039](https://github.com/macro-inc/macro/pull/13039), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Follow-up to #13007, from its audit.

**Observability.** The mailbox's new rollout check had no outcome on its span, and "rollout off" returned the same `not_an_agent` as "not seated", with only an unstructured log between them.
- `agent_credentials::agent_teammates_enabled` now has an `agent_teammates.rollout` span. It records the agent (telemetry id), `agent_teammates.enabled`, and `agent_teammates.off_reason` when it fails closed (`no_flags`, `no_creator`, `creator_lookup_failed`, `flags_failed`). This covers every caller (harness, auth, git, gateways, mailboxes, team_agents).
- `agent_mailbox.ensure` records `agent_mailbox.teammates_off`.

**Docs** made stale by #13007:
- `docs/agent-guide/passwords.md`: agent requests need `enable-agent-teammates` and `enable-passwords-v1`.
- `docs/agent-guide/agent-screen.md`, `notifications.md`: the DM Screen button, the member card's View screen, and the agent setup toast and inbox row follow `enable-agent-teammates`.
- `docs/design/agent-mailboxes.md`, `services/email_service/AGENTS.md`: mailboxes follow the creator's rollout and are off without `POSTHOG_API_KEY`.
- `crates/agent_credentials/AGENTS.md`: email_service now wires it.

**Checks:** `cargo test -p agent_credentials --features postgres`, `-p agent_mailbox --all-features`, `-p team_agents`; clippy on those crates with `--all-targets --all-features -D warnings`; `cargo fmt --check`; `just check` (PII scan OK).

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
