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
source: backfilled
---

# fix(teammate): fast browser loop review fixes

[#13105](https://github.com/macro-inc/macro/pull/13105), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Review of the browser fast loop (#12914) found hand-backs that lost their work or hid what failed, a subgoal that died with the mailbox even when no field needed it, mail it could miss, a one-time code that could come back in the final snapshot, and a few viewport and limit mismatches.

## Fix

- **Hand-backs:** a failed or invalid text-model answer hands back as `text_failed`, kept apart from a valid `null` (`no_text`). An unreadable mailbox hands back as `no_mailbox`, and only when an email or code field needs it. A final snapshot that fails keeps the steps and returns `page: { unavailable }`. A step budget that isn't a whole number from 1 is refused before any step.
- **Codes:** each poll reads every message that arrived since the subgoal started, following `nextCursor`. A code that was typed is never offered again. Codes the loop typed are replaced with a placeholder in the final snapshot, including the file it writes. A code split over one box per digit is not caught.
- **Viewport:** a text line with no box takes its nearest boxed ancestor's visibility. A human check below the fold no longer interrupts the loop.
- **Limits:** a long select option label is cut so its question fits Jev's 500 characters. The text model's schema carries the parser's 2,000-character limit, and its prompt is in the prompt snapshot suite.
- **Stale check:** an unnamed control is still matched by its empty name.
- **Batch decision endpoint:** documents its 502 and 503 responses. The cognition spec, the SDK types and the web client are regenerated.
- `DESIGN.md` and the browser prompt describe the new reasons and how codes are read.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/browser/test/fast-chromium.test.ts`
- `packages/teammate/behavior/capabilities/browser/test/fast-mailbox.test.ts`
- `packages/teammate/behavior/capabilities/browser/test/fast.test.ts`
- `packages/teammate/behavior/prompt/test/prompts.test.ts`

## Prior art

_not recorded_
