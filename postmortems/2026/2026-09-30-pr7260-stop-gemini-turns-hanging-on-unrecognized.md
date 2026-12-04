---
pr: 7260
title: "fix(agent): stop Gemini turns hanging on unrecognized thinking config"
date: 2026-09-30
area: "agent"
crates:
  - "agent"
paths:
  - "crates/agent/src/model/gemini.rs"
  - "crates/agent/src/model/gemini/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent): stop Gemini turns hanging on unrecognized thinking config

[#7260](https://github.com/macro-inc/macro/pull/7260), merged 2026-09-30.

## Symptom

Gemini agent turns sit silent until the idle timeout. Thinking config was sent as `generation_config` / `thinking_config` / `include_thoughts`. rig deserializes additional params into `AdditionalParameters` with camelCase names, so those keys never became `generationConfig`.

Two things follow from that miss:

- `includeThoughts` never reaches the API, so Gemini 3's default thinking produces no streamed summaries.
- rig only copies `max_tokens` onto `maxOutputTokens` when `generationConfig` parsed, so the request also has no output cap.

The model thinks with nothing to show and no limit. The turn looks stuck.

## Root cause

_not recorded_

## Fix

Send the camelCase keys rig actually reads. The unit test parses the params through rig's `AdditionalParameters` and checks that `includeThoughts` lands on `generationConfig` with no leftover unknown fields.

## How it was found

_not recorded_

## Prevention

- [x] `SQLX_OFFLINE=true cargo test -p agent --lib` (156 tests)
- [x] `just check`



<div><a href="https://cursor.com/agents/bc-9b7206b3-c9c9-42d2-900d-e1bed5ffb1fb?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-9b7206b3-c9c9-42d2-900d-e1bed5ffb1fb&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
