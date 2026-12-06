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
source: enriched
---

# fix(agent-teammates): trace the rollout check and document what #13007 gated

[#13039](https://github.com/macro-inc/macro/pull/13039), merged 2026-12-02.

## Symptom

Rollout-disabled mailbox requests and unseated agents produced the same error without a structured outcome to distinguish them.

## Root cause

`agent_teammates_enabled` and the mailbox ensure path lacked span fields for the rollout decision.

## Fix

Instrument the rollout in `agent_credentials/src/rollout.rs` with the outcome and fail-closed reason. Record the mailbox rollout-off result and update the affected guides.

## How it was found

The PR body identifies the gap during the preceding change's audit.

## Prevention

No new regression test added.

## Prior art

- [#13007](https://github.com/macro-inc/macro/pull/13007): added the mailbox rollout check instrumented here.
