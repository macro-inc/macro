---
pr: 13955
title: "fix(teammate): send a new agent's hello without a cold type-check"
date: 2026-12-04
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/capabilities/identity/prompt.ts"
  - "packages/teammate/behavior/capabilities/identity/test/identity.test.ts"
  - "packages/teammate/index.ts"
severity: user-facing
source: written
---

# fix(teammate): send a new agent's hello without a cold type-check

[#13955](https://github.com/macro-inc/macro/pull/13955), merged 2026-12-04.

## Symptom

A new teammate's first hello to its owner came 36 s after it started.

## Root cause

The hello goes out from a capability script, and every script is
type-checked first. On a new agent the checker was cold: 17 s of the wake
was `agent.capability_script.check` building the program. That agent ran a
runtime from before the checker warm-up, and the warm-up, where present,
only overlaps the first wake, which reaches its first script within seconds.

## Fix

The hello script with only its words filled in is recognized as already
checked (`isHelloScript`) and skips the check in both processes.

## How it was found

The owner timed a new teammate's hello; its trace showed the 17 s check.

## Prevention

`identity.test.ts` proves every literal `isHelloScript` accepts type-checks
against the real `dmOwner`, and that changed scripts are not accepted. The
script span's `agent.intro.since_start_ms` shows the hello's latency.

## Prior art

[#13346](https://github.com/macro-inc/macro/pull/13346) warmed the checker at
start; this removes the hello's dependence on it.
