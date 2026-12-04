---
pr: 13630
title: "fix(macrod): select models on agents that list them the legacy way"
date: 2026-12-04
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/src/harness.rs"
  - "crates/coding_agent_worker/src/harness/test.rs"
  - "crates/coding_agent_worker/src/legacy_models.rs"
  - "crates/coding_agent_worker/src/legacy_models/test.rs"
  - "crates/coding_agent_worker/src/main.rs"
  - "crates/coding_agent_worker/src/outbound/acp_probe.rs"
  - "crates/coding_agent_worker/src/outbound/acp_probe/test.rs"
severity: user-facing
source: written
---

# fix(macrod): select models on agents that list them the legacy way

[#13630](https://github.com/macro-inc/macro/pull/13630), merged 2026-12-04.

## Symptom

A machine running an ACP agent that predates session config options
(Hermes 0.21, for one) showed "Model selection is unsupported by this
machine". A session started with a model on such a machine stopped, because
the agent never confirmed the model.

## Root cause

Such agents list their models only in the unstable `models` catalog
(`availableModels`, `currentModelId`) of a session's opening answer, and
switch them with `session/set_model`. Macro reads and sets a model only
through the `model` config option: the model probe decoded `session/new`
into the SDK's typed answer, which drops `models`, so it found no model
option; and the session's `set_config_option` reached an agent that accepts
it but answers without a `model` option, so the session ended with
`ModelNotSelected`.

## Fix

`coding_agent_worker/src/legacy_models.rs` builds a `model` select from the
catalog when the agent advertises no `model` option of its own. The probe
reads `session/new` as raw JSON and adds it. The bridge adds it to the
opening answers of such sessions (and keeps it in later option lists), sends
Macro's `set_config_option` for it as `session/set_model`, and answers with
the full options, the chosen model current. Agents with their own `model`
option pass through untouched.

## How it was found

A user report, reproduced with the released macrod against Hermes 0.21.5
in its Docker image: the probe answered an empty option list, and
`set_config_option` for the model came back with no options.

## Prevention

`legacy_models/test.rs` covers the catalog translation, refusals, lost and
reopened sessions, and other options; `acp_probe/test.rs` probes an agent with only a legacy
catalog; `harness/test.rs` runs a bridge against a shell agent that takes
models only through `session/set_model`, and fails without the rewrite.

## Prior art

- [#7879](https://github.com/macro-inc/macro/pull/7879) (open): adds the
  legacy catalog to the model probe only; alone it offers models the agent
  never confirms through `set_config_option`, so sessions still stop.
- [#12422](https://github.com/macro-inc/macro/pull/12422)
  `postmortems/2026/2026-12-02-pr12422-explain-a-codex-sandbox-policy-refusal-instead-of.md`:
  the bridge already rewrites agent messages before they leave the machine;
  this follows that pattern.
- [#6546](https://github.com/macro-inc/macro/pull/6546)
  `postmortems/2026/2026-09-18-pr6546-connect-before-agent-creation-and-preserve.md`:
  model probes before agent creation; a probe that fails or times out
  ("Could not load models") is a separate cause.
