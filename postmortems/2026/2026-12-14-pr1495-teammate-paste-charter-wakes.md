---
pr: 1495
title: "fix(teammate): fix secret pasting, charter defaults, and live wakes"
date: 2026-12-14
area: "teammate"
crates:
  - "sdk"
  - "starter-agent"
  - "teammate"
paths:
  - "packages/sdk/src/events/hydrate/credential.ts"
  - "packages/sdk/src/events/receiver.ts"
  - "packages/sdk/src/events/types.ts"
  - "packages/sdk/tests/events.test.ts"
  - "packages/starter-agent/README.md"
  - "packages/teammate/.migrations/08/MIGRATION.md"
  - "packages/teammate/.migrations/08/main.ts"
  - "packages/teammate/.migrations/08/test/edited/after/README.md"
  - "packages/teammate/.migrations/08/test/edited/before/README.md"
  - "packages/teammate/.migrations/08/test/seeded/after/README.md"
  - "packages/teammate/.migrations/08/test/seeded/before/README.md"
  - "packages/teammate/behavior/agent/guards/mail-wake.ts"
  - "packages/teammate/behavior/agent/guards/test/mail-wake.test.ts"
  - "packages/teammate/behavior/capabilities/approvals/context.ts"
  - "packages/teammate/behavior/capabilities/approvals/ports.ts"
  - "packages/teammate/behavior/capabilities/approvals/test/approvals.test.ts"
  - "packages/teammate/behavior/capabilities/browser/bridge.ts"
  - "packages/teammate/behavior/capabilities/browser/browse.ts"
  - "packages/teammate/behavior/capabilities/browser/context.ts"
  - "packages/teammate/behavior/capabilities/browser/guidance.md"
  - "packages/teammate/behavior/capabilities/browser/index.ts"
  - "packages/teammate/behavior/capabilities/browser/prompt.md"
  - "packages/teammate/behavior/capabilities/browser/session.ts"
  - "packages/teammate/behavior/capabilities/browser/test/bridge.test.ts"
  - "packages/teammate/behavior/capabilities/browser/test/browse.test.ts"
  - "packages/teammate/behavior/capabilities/browser/test/chromium.test.ts"
  - "packages/teammate/behavior/capabilities/captcha/guidance.md"
  - "packages/teammate/behavior/capabilities/captcha/index.ts"
  - "packages/teammate/behavior/capabilities/screen/control.ts"
  - "packages/teammate/behavior/capabilities/screen/returned-carry-on.md"
  - "packages/teammate/behavior/capabilities/screen/returned-nothing.md"
  - "packages/teammate/behavior/capabilities/screen/test/control.test.ts"
  - "packages/teammate/behavior/capabilities/screen/test/events.test.ts"
  - "packages/teammate/behavior/capabilities/secrets/clipboard.ts"
  - "packages/teammate/behavior/capabilities/secrets/config.ts"
  - "packages/teammate/behavior/capabilities/secrets/context.ts"
  - "packages/teammate/behavior/capabilities/secrets/guidance.md"
  - "packages/teammate/behavior/capabilities/secrets/index.ts"
  - "packages/teammate/behavior/capabilities/secrets/ports.ts"
  - "packages/teammate/behavior/capabilities/secrets/test/clipboard.test.ts"
  - "packages/teammate/behavior/capabilities/secrets/test/requests.test.ts"
  - "packages/teammate/behavior/capabilities/secrets/test/store.test.ts"
  - "packages/teammate/behavior/capabilities/skills/context.ts"
  - "packages/teammate/behavior/capabilities/skills/steps.ts"
  - "packages/teammate/behavior/capabilities/skills/test/steps.test.ts"
  - "packages/teammate/behavior/contracts.ts"
  - "packages/teammate/behavior/events/handlers/approvals.ts"
  - "packages/teammate/behavior/events/handlers/secrets.ts"
  - "packages/teammate/behavior/events/sources/approvals.ts"
  - "packages/teammate/behavior/events/sources/secrets.ts"
  - "packages/teammate/behavior/index.ts"
  - "packages/teammate/behavior/prompt/charter/base-wins.md"
  - "packages/teammate/behavior/prompt/charter/macro.md"
  - "packages/teammate/behavior/prompt/charter/owner.md"
  - "packages/teammate/behavior/prompt/charter/trust.md"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
  - "packages/teammate/behavior/prompt/test/prompts.test.ts"
  - "packages/teammate/eval/world/index.ts"
severity: user-facing
source: written
---

# fix(teammate): fix secret pasting, charter defaults, and live wakes

[#1495](https://github.com/macro-inc/macro-internal/pull/1495).

## Symptom

Teammates failed to paste vault passwords into Chromium (`nothing_pasted`), refused explicit owner operational requests such as toggling a proxy or browser setting, waited up to 5 minutes (or missed wakes entirely) after vault access resolutions, approval card answers, and screen hand-backs, and ended silently after hand-backs instead of checking the screen and conversation.

## Root cause

- `packages/teammate/behavior/capabilities/secrets/clipboard.ts` invoked `xclip -selection clipboard -loops 1 -quiet`. Chromium sends at least two X11 `SelectionRequest`s (`TARGETS`, then `UTF8_STRING`) and Xvnc reads the selection within ~6 ms of ownership change, so `-loops 1` exited before `Ctrl+V` could paste.
- Charter and capability guidance (`base-wins.md`, `owner.md`, `macro.md`, `trust.md`, `browser/guidance.md`, `captcha/guidance.md`, `captcha/index.ts`) framed operational defaults (proxy/network/browser settings and retries) with the same absolute "never" language as hard safety boundaries.
- `packages/sdk/src/events/receiver.ts` dropped `passwords.access_request.resolved` during `hydrate()`, `secrets/context.ts` only listened to `passwords.credential_request.answered`, `approvals` had no live SSE listener for `agent_approvals.request.answered`, `screen/control.ts` only emitted `controlReturned` if `controlTaken` had previously been acknowledged, and `screen/returned-nothing.md` instructed the agent to end silently without inspecting the screen.

## Fix

- Removed `-loops` from `clipboard.ts` so `xclip` serves until `timeout` expires or another copy replaces the selection, and added direct in-process `fillSecret` (CDP `Input.insertText` + `markSecret` + CS-74 redaction across `Seen` and errors) wired through `/local/browser/fill-secret`, `skills/steps.ts`, and `mail-wake.ts`.
- Separated hard safety boundaries from operational defaults in the charter and capability prompts so explicit owner operational instructions in Macro are followed while security and approval boundaries remain firm.
- Allowed and hydrated `passwords.access_request.resolved` in the SDK, subscribed secrets and approvals to their live SSE events with `onError` logging, updated `screen/control.ts` to emit `controlReturned` when `observed.drive?.returnedAt` is present for an unacknowledged drive, updated hand-back prompts, and added brain migration `08` plus `packages/starter-agent/README.md` sync.

## How it was found

Live reproduction on Chromium + Xvnc for `xclip -loops 1`, paired with runtime trace and source inspection of the SDK event hydrator, teammate SSE sources, screen-control state machine, and charter prompts.

## Prevention

Added unit and integration coverage in `clipboard.test.ts`, `store.test.ts`, `bridge.test.ts`, `browse.test.ts`, `chromium.test.ts`, `steps.test.ts`, `mail-wake.test.ts`, `requests.test.ts`, `approvals.test.ts`, `control.test.ts`, `events.test.ts`, `prompts.test.ts`, `catalog.test.ts`, and `packages/sdk/tests/events.test.ts`.

## Prior art

- `#13363` (`3cc80f6c564`): prior teammate clipboard secret mark and paste handling work.
- `#14175` (`d5c4f8a3de0`): prior teammate credential/approval request wake wiring.
