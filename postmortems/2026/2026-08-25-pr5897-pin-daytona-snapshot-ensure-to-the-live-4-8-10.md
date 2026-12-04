---
pr: 5897
title: "fix(ci): pin Daytona snapshot ensure to the live 4/8/10 quota"
date: 2026-08-25
area: "ci"
crates:
  - "agent_harness"
  - "agent_session"
  - "sdk"
  - "web"
paths:
  - ".github/workflows/ensure_daytona_snapshot.yml"
  - "apps/web/src/features/block-agent/ui/SandboxSizeSelector.tsx"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/sandboxSize.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "apps/web/tsconfig.json"
  - "crates/agent_harness/justfile"
  - "crates/agent_harness/sandbox_sizes.json"
  - "crates/agent_harness/src/domain/sandbox.rs"
  - "crates/agent_harness/src/domain/sandbox/test.rs"
  - "crates/agent_harness/src/outbound/daytona/manager.rs"
  - "crates/agent_session/src/domain/sandbox_size.rs"
  - "docs/AGENT_SANDBOX_SIZE_PLAN.md"
  - "packages/sdk/generated/agent-harness/types.gen.ts"
  - "packages/sdk/specs/agent-harness.json"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/ensure_daytona_snapshot.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/ensure_daytona_snapshot/test.rs"
severity: ci
source: enriched
---

# fix(ci): pin Daytona snapshot ensure to the live 4/8/10 quota

[#5897](https://github.com/macro-inc/macro/pull/5897), merged 2026-08-25.

## Symptom

_not recorded_

## Root cause

Snapshot CI and the sandbox size selector maintained repeated resource definitions.

## Fix

Define sandbox sizes in `crates/agent_harness/sandbox_sizes.json` and use the table for runtime sizes and the selector. Set the snapshot workflow to 4 CPUs, 8 GB memory, and 10 GB disk.

## How it was found

_not recorded_

## Prevention

Check the resource table in `crates/agent_harness/src/domain/sandbox/test.rs` and workflow settings in `ensure_daytona_snapshot/test.rs`.

## Prior art

None found.
