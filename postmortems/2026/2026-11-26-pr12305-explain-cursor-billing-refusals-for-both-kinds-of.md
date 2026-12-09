---
pr: 12305
title: "fix(agents): explain Cursor billing refusals for both kinds of plan"
date: 2026-11-26
area: "agents"
crates:
  - "cursor_cloud_agents"
  - "docs"
  - "web"
paths:
  - "apps/docs/AI/cursor.mdx"
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "crates/cursor_cloud_agents/src/api.rs"
  - "crates/cursor_cloud_agents/src/api/test.rs"
  - "crates/cursor_cloud_agents/src/domain/error.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test.rs"
  - "crates/cursor_cloud_agents/src/inbound/acp/test.rs"
  - "crates/cursor_cloud_agents/src/testing.rs"
severity: user-facing
source: enriched
---

# fix(agents): explain Cursor billing refusals for both kinds of plan

[#12305](https://github.com/macro-inc/macro/pull/12305), merged 2026-11-26.

## Symptom

An agent run blocked by depleted prepaid credit instead told the user to raise a legacy spending limit.

## Root cause

Both provider refusals used `usage_limit_exceeded`, and the error mapping treated every one as the legacy limit case.

## Fix

Classify the provider response wording in `cursor_cloud_agents` and give prepaid and legacy failures different guidance. Update the billing help in `apps/docs/AI/cursor.mdx`.

## How it was found

_not recorded_

## Prevention

Update API, service, and ACP error tests for billing refusal classification.

## Prior art

None found.
