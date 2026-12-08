---
pr: 14316
title: "fix(agent_harness): sandboxes call Anthropic through the session gateway, not on Macro's key"
date: 2026-12-06
area: "agent_harness"
crates:
  - "agent_harness"
  - "agent_harness_service"
paths:
  - "crates/agent_harness/src/domain/model.rs"
  - "crates/agent_harness/src/domain/model/test.rs"
  - "crates/agent_harness/src/outbound/daytona/manager.rs"
  - "crates/agent_harness/src/outbound/daytona/mod.rs"
  - "crates/agent_harness/src/outbound/daytona/types.rs"
  - "crates/agent_harness/src/outbound/local/manager.rs"
  - "crates/agent_harness/src/outbound/local/manager/test.rs"
  - "services/agent_harness_service/src/anthropic_gateway.rs"
  - "services/agent_harness_service/src/anthropic_gateway/test.rs"
  - "services/agent_harness_service/src/config.rs"
  - "services/agent_harness_service/src/containers/test.rs"
  - "services/agent_harness_service/src/lib.rs"
severity: user-facing
source: written
---

# fix(agent_harness): sandboxes call Anthropic through the session gateway, not on Macro's key

[#14316](https://github.com/macro-inc/macro/pull/14316), merged 2026-12-06.

## Symptom

Every managed sandbox's environment held Macro's raw Anthropic API key. Anything running in the sandbox could read it, and nothing metered the sandbox's model calls.

## Root cause

When opencode became the sandbox runtime (#5900), its `anthropic` provider was switched on by injecting the deployment's `ANTHROPIC_API_KEY` at sandbox creation. Later, #5756 moved the repository credential behind the egress proxy, but the model key stayed in the sandbox, and the session Anthropic gateway only served sessions on a Macro computer.

## Fix

The sandbox gets only the session token. opencode's `anthropic` provider is pointed at the egress's Anthropic gateway through `OPENCODE_CONFIG_CONTENT`, with the token as its API key. The gateway accepts the token as `x-api-key`, serves the sandboxed coder's sessions, and admits and bills the owner. No manager carries a provider key.

## How it was found

Code reading during the metered-gateway audit of paid call paths.

## Prevention

- `the_sandbox_reaches_anthropic_only_through_the_egress_gateway` pins the sandbox environment: the session token and the gateway URL only.
- The local manager test asserts no provider key or GitHub credential in the environment.
- Gateway tests cover the `x-api-key` sandbox path and its refusal for a session that is neither sandboxed nor on a computer.

## Prior art

- #5756: the sandbox holds one revocable session token, and the egress proxy stamps every real credential. This finishes that for the model key.
- #5900: the change that put the raw key in the sandbox environment.
- #13490: model-authored code in a sandbox must not run with the agent's credentials.
- #9989: credentials handed to a runtime leaked into storage.
