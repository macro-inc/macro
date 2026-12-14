---
pr: 1515
title: "fix(teammate): relay call voice fetches, unify reasoning effort, and fix browser automation"
date: 2026-12-14
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/starter-agent/README.md"
  - "packages/teammate/.migrations/09/MIGRATION.md"
  - "packages/teammate/.migrations/09/main.ts"
  - "packages/teammate/.migrations/09/test/edited/after/README.md"
  - "packages/teammate/.migrations/09/test/edited/before/README.md"
  - "packages/teammate/.migrations/09/test/seeded/after/README.md"
  - "packages/teammate/.migrations/09/test/seeded/before/README.md"
  - "packages/teammate/ARCHITECTURE.md"
  - "packages/teammate/behavior/agent/pi/test/pi.test.ts"
  - "packages/teammate/behavior/agent/pi/test/sol-wake.test.ts"
  - "packages/teammate/behavior/agent/roles.json"
  - "packages/teammate/behavior/agent/roles.ts"
  - "packages/teammate/behavior/agent/test/roles.test.ts"
  - "packages/teammate/behavior/capabilities/browser/context.ts"
  - "packages/teammate/behavior/capabilities/browser/danger.ts"
  - "packages/teammate/behavior/capabilities/browser/fast/decision.ts"
  - "packages/teammate/behavior/capabilities/browser/fast/loop.ts"
  - "packages/teammate/behavior/capabilities/browser/fast/observe.ts"
  - "packages/teammate/behavior/capabilities/browser/prompt.md"
  - "packages/teammate/behavior/capabilities/browser/session.ts"
  - "packages/teammate/behavior/capabilities/browser/test/danger.test.ts"
  - "packages/teammate/behavior/capabilities/browser/test/fast.test.ts"
  - "packages/teammate/behavior/capabilities/calls/brain.ts"
  - "packages/teammate/behavior/capabilities/calls/rules.md"
  - "packages/teammate/behavior/capabilities/calls/test/voice-file.test.ts"
  - "packages/teammate/behavior/capabilities/calls/voice-file.ts"
  - "packages/teammate/behavior/capabilities/profile/context.ts"
  - "packages/teammate/behavior/capabilities/profile/index.ts"
  - "packages/teammate/behavior/capabilities/profile/test/profile.test.ts"
  - "packages/teammate/behavior/capabilities/skills/context.ts"
  - "packages/teammate/behavior/capabilities/skills/kit.ts"
  - "packages/teammate/behavior/capabilities/skills/replay.ts"
  - "packages/teammate/behavior/capabilities/skills/skill.ts"
  - "packages/teammate/behavior/capabilities/skills/steps.ts"
  - "packages/teammate/behavior/capabilities/skills/subgoal.ts"
  - "packages/teammate/behavior/capabilities/skills/telemetry.ts"
  - "packages/teammate/behavior/capabilities/skills/test/steps.test.ts"
  - "packages/teammate/behavior/capabilities/skills/test/telemetry.test.ts"
  - "packages/teammate/behavior/prompt/charter/owner.md"
  - "packages/teammate/behavior/prompt/charter/trust.md"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
  - "packages/teammate/behavior/prompt/test/prompts.test.ts"
  - "packages/teammate/skills/sign-up/guidance.md"
  - "packages/teammate/skills/sign-up/skill.ts"
  - "packages/teammate/skills/sign-up/test/sign-up.test.ts"
  - "packages/teammate/skills/versions.json"
  - "postmortems/2026/2026-12-14-pr1515-teammate-voice-effort-browser.md"
severity: user-facing
source: written
---

# fix(teammate): relay call voice fetches, unify reasoning effort, and fix browser automation

[#1515](https://github.com/macro-inc/macro/pull/1515).

## Symptom

1. Changing a teammate's call voice succeeded in Macro, yet calls rejoined and continued speaking in the old voice.
2. Retried job sessions switched reasoning effort from `low` to `high`, invalidating prompt caches.
3. Teammates stalled when accepting terms outside an exact-host sign-up mandate, failed to set up missing free prerequisite accounts autonomously, and left stray vault logins on provider-only sign-in pages.
4. Browser skill subgoals died immediately with `unanswered`, and the fast browser loop failed or spun slowly on multi-step forms with custom ARIA dropdowns and floating-label inputs.

## Root cause

1. `voiceGit` in `calls/voice-file.ts` did not wrap git commands in `scriptGit` when `side.kind === 'script'`, so sandboxed `joinCall` processes had no remote credentials and every `git fetch` exited 128, falling back to stale `refs/remotes/origin/main:config/voice.json`. `setVoice` did not refresh local refs, and `calls/rules.md` promised a rejoin even on placed calls.
2. `roles.json` ran `brain` at `low` and `wakeRole` switched job retries to `deep` (`high`) after two failed runs.
3. `browser/danger.ts` flagged terms acceptance as `accept_terms` and required an exact-host sign-up mandate; `skills/sign-up/skill.ts` called `vault.newLogin` before inspecting the page and did not auto-populate default profile facts.
4. `skills/subgoal.ts` and `skills/steps.ts` validated refs with `/^e\d+$/`, rejecting Playwright's frame-prefixed AI snapshot refs (such as `f16e36`). In `browser/fast`, non-editable custom ARIA comboboxes offered `TYPE_TEXT`, `stale:` errors never incremented a failure cap, `fieldKind` ran 3 sequential `getAttribute` calls and mislabeled detached nodes as `'password'`, `fastAct` re-observed before SPA clicks settled, and `act()` ran a 2.5s `networkidle` + 300ms popup sleep on every input action plus an uncached `/json/version` probe per step.

## Fix

1. Route `voiceGit` through `scriptGit` with a bounded timeout on `side.kind === 'script'`, run a best-effort ref refresh in `setVoice`, and align `calls/rules.md` and `change_voice` docs with placed-call behavior.
2. Set `brain` and `deep` to `thinking: "medium"` and simplify `wakeRole` to always return `'brain'` while preserving `Roles` schema compatibility.
3. Always allow terms acceptance in `browser/danger.ts`, update charter and sign-up guidance for generic autonomy on missing free prerequisites, and update `sign-up` (v6) to auto-populate profile facts and detect provider-only pages before creating a vault login.
4. Accept frame-prefixed refs (`/^(?:f\d+)*e\d+$/`), inspect fields in a single evaluate that skips detached nodes and strips `TYPE_TEXT` from non-editable custom ARIA comboboxes, add a click+type fallback in `fillField`, cap consecutive `stale:` errors at 2, exclude transient `active` focus state from fingerprints, skip `(optional)` fields unless named in the goal, add a 350ms post-click transition wait in `fastAct`, split `act()` settle modes, cache `waitForBrowser()` while connected, scale `pressSequentially` timeouts, and add brain migration `09` synced with `packages/starter-agent/README.md`.

## How it was found

Live production trace analysis and code inspection of teammate call joins, wake spans, skill runs, and browser steps.

## Prevention

- `calls/test/voice-file.test.ts` and `profile/test/profile.test.ts` test `voiceGit` relay behavior on `side.kind === 'script'` and best-effort ref refresh on `setVoice`.
- `agent/test/roles.test.ts`, `pi/test/pi.test.ts`, and `pi/test/sol-wake.test.ts` pin consistent `medium` reasoning effort and backward-compatible `deep` overrides.
- `browser/test/danger.test.ts`, `prompt/test/prompts.test.ts`, `skills/test/steps.test.ts`, `skills/sign-up/test/sign-up.test.ts`, `browser/test/fast.test.ts`, and `migrations/test/catalog.test.ts` cover always-allowed terms acceptance, frame-prefixed refs, provider-only sign-up detection, profile auto-population, non-editable ARIA comboboxes, stale caps, focus-free fingerprints, and migration `09`.

## Prior art

- [#13990](https://github.com/macro-inc/macro/pull/13990) `postmortems/2026/2026-12-04-pr13990-say-when-a-call-s-voice-isn-t-read-from-the-remote-s-main.md`: introduced shared `voiceGit` and `agent.voice_read` spans after `scriptGit` existed, omitting the relay wrap.
- [#13903](https://github.com/macro-inc/macro/pull/13903) `postmortems/2026/2026-12-04-pr13903-read-the-voice-setting-where-the-next-call-reads-it.md`: aligned settings and About to read `refs/remotes/origin/main:config/voice.json` without a live fetch.
- [#13544](https://github.com/macro-inc/macro/pull/13544) `postmortems/2026/2026-12-04-pr13544-finish-sign-ups-with-a-pasted-generated-password.md`: routed sign-ups through `macro/sign-up` and hardened empty password hand-backs.
- [#13105](https://github.com/macro-inc/macro/pull/13105) `postmortems/2026/2026-12-02-pr13105-fast-browser-loop-review-fixes.md`: tightened fast-loop hand-back states and failure handling.
