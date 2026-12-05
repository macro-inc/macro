---
pr: 11899
title: "fix(agents): let users type their own answer to an AskUser choice"
date: 2026-12-02
area: "agents"
crates:
  - "agent_inmem"
paths:
  - "crates/agent_inmem/src/domain/agent.rs"
  - "crates/agent_inmem/src/domain/agent/test.rs"
  - "crates/agent_inmem/src/domain/user_input.rs"
  - "crates/agent_inmem/src/inbound/ask_user.rs"
  - "docs/design/acp-elicitation.md"
severity: user-facing
source: enriched
---

# fix(agents): let users type their own answer to an AskUser choice

[#11899](https://github.com/macro-inc/macro/pull/11899), merged 2026-12-02.

## Symptom

A multiple-choice question from the built-in agent could leave no way to type a custom answer.

## Root cause

`AskUser` sent only the offered choices, so a model-generated Other option was an ordinary selection without a text field.

## Fix

`agent_inmem/src/domain/agent.rs` adds the marked free-text companion used by the existing question UI. The tool description tells the model the Other field is already available.

## How it was found

A report showed an Other option that did not open a text field.

## Prevention

`agent_inmem/src/domain/agent/test.rs` covers a typed response to a question with options.

## Prior art

- [#11628](https://github.com/macro-inc/macro/pull/11628): Rendered live agent questions as cards.
