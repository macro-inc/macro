---
pr: 11670
title: "fix(macro-box): give Docker agent computers the agent inbox"
date: 2026-12-01
area: "macro-box"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/src/agent_env.rs"
  - "crates/coding_agent_worker/src/agent_env/test.rs"
  - "docs/architecture/firecracker-computers-security.md"
  - "docs/design/agent-teammates.md"
  - "nix/macro-box/AGENTS.md"
  - "nix/macro-box/_agent-inbox.nix"
  - "nix/macro-box/_firecracker-restore.nix"
  - "nix/macro-box/_firecracker-test.nix"
  - "nix/macro-box/_guest.nix"
  - "nix/macro-box/_vm-test.nix"
  - "nix/macro-box/files/test-docker-agent-inbox.sh"
severity: user-facing
source: enriched
---

# fix(macro-box): give Docker agent computers the agent inbox

[#11670](https://github.com/macro-inc/macro/pull/11670), merged 2026-12-01.

## Symptom

A local Docker agent computer rejected ApplyAgent and never started its agent service.

## Root cause

The guest inbox and root unit that installed `agent.env` existed only on the Firecracker path.

## Fix

Move the inbox and apply units into shared `nix/macro-box/_agent-inbox.nix` and import it from the common guest config. The Docker backend receives the same staging path.

## How it was found

_not recorded_

## Prevention

Updated agent environment coverage in `coding_agent_worker/src/agent_env/test.rs`.

## Prior art

None found.
