---
pr: 7009
title: "fix(agent-harness): give agents the prompt's thread and reply target"
date: 2026-09-25
area: "agent-harness"
crates:
  - "agent_harness"
  - "lexical-core"
  - "lexical-service"
  - "lexical_client"
paths:
  - "crates/agent_harness/src/domain/model.rs"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_harness/src/outbound/agent_prompt_composer.rs"
  - "crates/agent_harness/src/outbound/agent_prompt_composer/test.rs"
  - "crates/agent_harness/src/outbound/channel_prompt_context.rs"
  - "crates/agent_harness/src/outbound/channel_prompt_context/test.rs"
  - "crates/lexical_client/src/parse_markdown.rs"
  - "packages/lexical-core/tests/agent-context.test.ts"
  - "packages/lexical-core/transformers/xml/codecs.ts"
  - "packages/lexical-core/transformers/xml/index.ts"
  - "packages/lexical-core/utils/agent-context.ts"
  - "services/lexical-service/src/endpoints/agent-context.ts"
severity: user-facing
source: enriched
---

# fix(agent-harness): give agents the prompt's thread and reply target

[#7009](https://github.com/macro-inc/macro/pull/7009), merged 2026-09-25.

## Symptom

An agent mentioned in a channel thread could respond to a different thread or miss the
replied-to conversation.

## Root cause

The prompt harness supplied one flat window of recent channel messages without a
prompting message ID or reply target.

## Fix

`crates/agent_harness/src/domain/model.rs` represents message identity, threads, and
reply targets explicitly. The context fetcher and
`src/outbound/agent_prompt_composer.rs` carry the prompting thread, reply target, and
background separately into the serialized agent context.

## How it was found

_not recorded_

## Prevention

`crates/agent_harness/src/outbound/channel_prompt_context/test.rs` and
`agent_prompt_composer/test.rs` cover context loading and composition.
`packages/lexical-core/tests/agent-context.test.ts` covers the serialized context, and
the harness service tests use the new structure.

## Prior art

None found.
