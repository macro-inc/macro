---
pr: 13105
title: "fix(teammate): fast browser loop review fixes"
date: 2026-12-02
area: "teammate"
crates:
  - "agent_harness_service"
  - "sdk"
  - "teammate"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-cognition/openapi.json"
  - "packages/sdk/generated/cognition/types.gen.ts"
  - "packages/sdk/specs/cognition.json"
  - "packages/teammate/behavior/capabilities/browser/DESIGN.md"
  - "packages/teammate/behavior/capabilities/browser/browse.ts"
  - "packages/teammate/behavior/capabilities/browser/fast/decision.ts"
  - "packages/teammate/behavior/capabilities/browser/fast/loop.ts"
  - "packages/teammate/behavior/capabilities/browser/fast/mailbox.ts"
  - "packages/teammate/behavior/capabilities/browser/fast/observe.ts"
  - "packages/teammate/behavior/capabilities/browser/fast/text.ts"
  - "packages/teammate/behavior/capabilities/browser/prompt.md"
  - "packages/teammate/behavior/capabilities/browser/session.ts"
  - "packages/teammate/behavior/capabilities/browser/test/fast-chromium.test.ts"
  - "packages/teammate/behavior/capabilities/browser/test/fast-mailbox.test.ts"
  - "packages/teammate/behavior/capabilities/browser/test/fast.test.ts"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
  - "packages/teammate/behavior/prompt/test/prompts.test.ts"
  - "services/agent_harness_service/src/cognition/api/decisions.rs"
severity: user-facing
source: enriched
---

# fix(teammate): fast browser loop review fixes

[#13105](https://github.com/macro-inc/macro/pull/13105), merged 2026-12-02.

## Symptom

Browser tasks could lose their completed steps when a final snapshot failed or stop on a mailbox error when no field needed the mailbox.

## Root cause

The fast loop treated invalid model output like an empty answer and let snapshot and mailbox failures terminate unrelated work.

## Fix

The browser flow distinguishes invalid answers, unavailable mailboxes, and unavailable snapshots, and preserves completed steps on hand-back. It validates the step budget and adjusts viewport checks. Cognition documents batch-decision failure responses.

## How it was found

Review of the fast browser loop identified the failure paths.

## Prevention

`packages/teammate/behavior/capabilities/browser/test/fast.test.ts`, `fast-mailbox.test.ts`, and `fast-chromium.test.ts` cover failure states and viewport behavior.

## Prior art

- [#12914](https://github.com/macro-inc/macro/pull/12914): introduced the fast browser loop under review.
