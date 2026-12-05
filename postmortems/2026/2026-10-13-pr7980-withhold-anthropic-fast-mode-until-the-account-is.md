---
pr: 7980
title: "fix(ai): withhold Anthropic fast mode until the account is approved"
date: 2026-10-13
area: "ai"
crates:
  - "agent"
  - "agent_inmem"
  - "web"
paths:
  - "apps/web/src/components/ui/components/SpeedToggle.docs.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/SpeedToggle.test.tsx"
  - "apps/web/src/lib/core/component/AI/constant/speed.ts"
  - "crates/agent/src/model/metering/per_call.rs"
  - "crates/agent/src/model/speed.rs"
  - "crates/agent/src/model/speed/test.rs"
  - "crates/agent_inmem/src/domain/agent/test.rs"
  - "crates/agent_inmem/src/domain/model_options/test.rs"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(ai): withhold Anthropic fast mode until the account is approved

[#7980](https://github.com/macro-inc/macro/pull/7980), merged 2026-10-13.

## Symptom

The composer offered a fast speed for a model whose provider rejected it for the configured account.

## Root cause

`acceleratedSpeed` and `ModelSpeed::supported` treated model support as sufficient to advertise the speed, without accounting for approval.

## Fix

The browser removes the affected model from the accelerated speed control, and `agent/src/model/speed.rs` withholds the tier for requests. Metering uses a separate `billable` predicate so reported fast usage can still be priced.

## How it was found

_not recorded_

## Prevention

`crates/agent/src/model/speed/test.rs`, the agent-memory speed and model-option tests, and `apps/web/src/lib/core/component/AI/component/input/SpeedToggle.test.tsx` check the advertised, requested, and metered speed behavior.

## Prior art

None found.
