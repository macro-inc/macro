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
source: backfilled
---

# fix(agents): link to the environment on dev and stop offering to send held reviews

[#10045](https://github.com/macro-inc/macro/pull/10045), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

On dev, agents linked items they made or found to prod (`https://macro.com/app/...`), for example forms and canvases. Code-mode programs build the SDK client from the token and service hosts only, so the SDK fell back to its prod default for `webAppUrl`, and every `webUrl()` pointed at macro.com.

After presenting an email review, agents also ended with "Should I kick it off?" right after saying they wouldn't send it (e.g. "draft it, don't send"). The review guidance told them to ask that after every review.

MACRO-4965

## Fix

```
macro_service_urls ──► sdk_endpoints() ──► RunEnvironment.endpoints { hosts, webAppUrl }
                                              │ (stdin, once)
                                              ▼
                       bootstrap.mjs: new Macro({ token, hosts, webAppUrl })
                                              │  main({ token, hosts, webAppUrl, macro, ... })
                                              ▼
                                   webUrl() → https://dev.macro.com/app/...
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
