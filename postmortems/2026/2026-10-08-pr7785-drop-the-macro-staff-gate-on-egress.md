---
pr: 7785
title: "fix(agent-egress): drop the Macro-staff gate on egress"
date: 2026-10-08
area: "agent-egress"
crates:
  - "agent_egress"
paths:
  - "crates/agent_egress/src/domain/service.rs"
  - "crates/agent_egress/src/domain/service/test.rs"
severity: user-facing
source: enriched
---

# fix(agent-egress): drop the Macro-staff gate on egress

[#7785](https://github.com/macro-inc/macro/pull/7785), merged 2026-10-08.

## Symptom

Non-staff owners of in-process agent sessions could not use workspace or connected-app MCP tools. Each turn retried the refused connections.

## Root cause

`EgressServiceImpl::proxy` rejected destinations other than preview for non-staff owners even when a valid owner grant supplied the connection's authorization.

## Fix

`agent_egress/src/domain/service.rs` removes the staff gate for these proxy requests. Credential resolution remains scoped to the session owner's grant.

## How it was found

Production logs showed repeated connection failures because rejected dials were not pooled.

## Prevention

`crates/agent_egress/src/domain/service/test.rs` replaces refusal coverage with a case that resolves and forwards an outside owner's own credentials.

## Prior art

- [#7159](https://github.com/macro-inc/macro/pull/7159): Addressed preview availability and MCP connection failures.
- [#7164](https://github.com/macro-inc/macro/pull/7164): Addressed the preview exception and MCP failure observability in the same path.
