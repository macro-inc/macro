---
pr: 6458
title: "fix(codex): a codex session provisions without a repository url"
date: 2026-09-16
area: "codex"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/open.rs"
  - "crates/agent_harness/src/outbound/egress.rs"
  - "crates/agent_harness/src/outbound/egress/test.rs"
  - "crates/agent_harness/src/testing/helpers/egress.rs"
severity: user-facing
source: enriched
---

# fix(codex): a codex session provisions without a repository url

[#6458](https://github.com/macro-inc/macro/pull/6458), merged 2026-09-16.

## Symptom

Cloud agent session creation returned 500 in development with a repository URL validation error.

## Root cause

`EgressProvisioner::provision` required a repository string and parsed it even for sessions that use their own cloud checkout. That path supplied an empty string.

## Fix

Session creation represents the repository as absent for cloud sessions that clone nothing locally. The egress port accepts an optional URL and validates it when supplied.

## How it was found

Development traces showed the session creation request failed during egress provisioning with an empty repository URL.

## Prevention

`crates/agent_harness/src/outbound/egress/test.rs` adds coverage for provisioning without a repository.

## Prior art

None found.
