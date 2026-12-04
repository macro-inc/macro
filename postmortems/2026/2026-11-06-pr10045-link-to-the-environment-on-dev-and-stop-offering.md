---
pr: 10045
title: "fix(agents): link to the environment on dev and stop offering to send held reviews"
date: 2026-11-06
area: "agents"
crates:
  - "agent_code_mode"
  - "agent_harness_service"
  - "code_execution"
  - "prompt"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/agent_code_mode/SKILL.md"
  - "crates/agent_code_mode/src/inbound/reviews.rs"
  - "crates/agent_code_mode/src/inbound/reviews/test.rs"
  - "crates/agent_code_mode/src/inbound/toolset.rs"
  - "crates/agent_code_mode/src/inbound/toolset/session/overview.md"
  - "crates/agent_code_mode/src/inbound/toolset/user/execute_code.md"
  - "crates/agent_code_mode/src/inbound/toolset/user/overview.md"
  - "crates/code_execution/AGENTS.md"
  - "crates/code_execution/README.md"
  - "crates/code_execution/src/domain/models.rs"
  - "crates/code_execution/src/outbound/deno.rs"
  - "crates/code_execution/src/outbound/deno/bootstrap.mjs"
  - "crates/code_execution/src/outbound/deno/test.rs"
  - "crates/prompt/src/mentions.rs"
  - "crates/prompt/src/user_tools/code_mode.md"
  - "crates/prompt/src/user_tools/test.rs"
  - "docs/agent-guide/ai-chat.md"
  - "packages/sdk/src/entities/documents/namespace.ts"
  - "services/agent_harness_service/src/code_mode.rs"
  - "services/agent_harness_service/src/main.rs"
  - "services/agent_harness_service/src/routine_code.rs"
  - "services/agent_harness_service/src/routine_code/test.rs"
severity: user-facing
source: enriched
---

# fix(agents): link to the environment on dev and stop offering to send held reviews

[#10045](https://github.com/macro-inc/macro/pull/10045), merged 2026-11-06.

## Symptom

Development agents linked to production pages, and email review could end with a send offer despite an explicit request to draft only.

## Root cause

Code-mode `RunEnvironment` provided service hosts without `webAppUrl`, so SDK links used the production default. Review guidance instructed agents to offer sending after every review.

## Fix

The code execution context and Deno bootstrap carry `SdkEndpoints`, including the web origin, into the SDK client and `main`. The review rules stop requesting a send follow-up when the user explicitly ruled it out.

## How it was found

_not recorded_

## Prevention

`crates/code_execution/src/outbound/deno/test.rs` checks links from supplied and manually built clients. `crates/agent_code_mode/src/inbound/reviews/test.rs` and `crates/prompt/src/user_tools/test.rs` cover the review instructions.

## Prior art

None found.
