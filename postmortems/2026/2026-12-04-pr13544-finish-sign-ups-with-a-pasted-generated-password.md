---
pr: 13544
title: "fix(teammate): finish sign-ups with a pasted, generated password and the sign-up skill"
date: 2026-12-04
area: "teammate"
crates:
  - "@macro-inc/teammate"
paths:
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/capabilities/browser/DESIGN.md"
  - "packages/teammate/behavior/capabilities/browser/browse.ts"
  - "packages/teammate/behavior/capabilities/browser/fast/loop.ts"
  - "packages/teammate/behavior/capabilities/browser/guidance.md"
  - "packages/teammate/behavior/capabilities/browser/index.ts"
  - "packages/teammate/behavior/capabilities/browser/prompt.md"
  - "packages/teammate/behavior/capabilities/browser/session.ts"
  - "packages/teammate/behavior/capabilities/browser/test/chromium.test.ts"
  - "packages/teammate/behavior/capabilities/browser/test/fast.test.ts"
  - "packages/teammate/behavior/capabilities/secrets/context.ts"
  - "packages/teammate/behavior/capabilities/secrets/guidance.md"
  - "packages/teammate/behavior/capabilities/secrets/index.ts"
  - "packages/teammate/behavior/capabilities/secrets/ports.ts"
  - "packages/teammate/behavior/capabilities/secrets/test/rig.ts"
  - "packages/teammate/behavior/capabilities/secrets/test/secrets.test.ts"
  - "packages/teammate/behavior/capabilities/skills/context.ts"
  - "packages/teammate/behavior/capabilities/skills/routing.ts"
  - "packages/teammate/behavior/capabilities/skills/steps.ts"
  - "packages/teammate/behavior/capabilities/skills/test/routing.test.ts"
  - "packages/teammate/behavior/capabilities/skills/test/steps.test.ts"
  - "packages/teammate/behavior/capabilities/tools/secrets.ts"
  - "packages/teammate/behavior/capabilities/tools/test/capabilities.test.ts"
  - "packages/teammate/behavior/capabilities/tools/test/tools.test.ts"
  - "packages/teammate/behavior/prompt/charter/trust.md"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
  - "packages/teammate/skills/log-in/skill.ts"
  - "packages/teammate/skills/log-in/test/log-in.test.ts"
  - "packages/teammate/skills/versions.json"
severity: user-facing
source: written
---

# fix(teammate): finish sign-ups with a pasted, generated password and the sign-up skill

[#13544](https://github.com/macro-inc/macro/pull/13544), merged 2026-12-04.

## Symptom

A teammate signing up for a site on its own filled in its name and email, called the form done with the password empty, and never finished the account. A later paste reported ok though nothing was pasted.

## Root cause

Four gaps lined up. The fast loop's DONE decision never looked at the page's empty password field. `pasteInto` sent Ctrl+V without checking the field changed, and the clipboard holds a secret for one paste or 20 seconds. The routed sign-up skill was only described as something that "may fit", while the browser prompt sent sign-ups to `runSubgoal`, so the skill never ran. With no way to store a login whose password it never sees, the agent improvised a password on a page of its own; the skills' generator was also biased (`byte % 70`).

## Fix

DONE with an empty password field in view hands back `secret_field`. A paste reads the field's length before and 300 ms after and fails `nothing_pasted:` when it didn't grow. The routed section and the charter send sign-up and log-in to their skills first. One unbiased generator makes every password, through `createSecret`'s `{ generated: true }`. `log-in` v2 treats a password field still shown after submit as a refused password, not a code to wait for.

## How it was found

The traces and logs of a live sign-up on dev.

## Prevention

`fast.test.ts` reproduces the sign-up form with an empty password; `chromium.test.ts` pastes an empty clipboard; `steps.test.ts` covers the skill's second copy; `secrets.test.ts` and `tools.test.ts` cover the generator; `log-in.test.ts` covers the refused password.

## Prior art

- [#13105](https://github.com/macro-inc/macro/pull/13105) postmortems/2026/2026-12-02-pr13105-fast-browser-loop-review-fixes.md: the fast loop's hand-back paths needed explicit cases; DONE was still trusted as given.
