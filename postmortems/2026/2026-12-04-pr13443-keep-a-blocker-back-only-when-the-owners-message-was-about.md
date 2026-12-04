---
pr: 13443
title: "fix(teammate): keep a blocker back only when the owner's message was about something else"
date: 2026-12-04
area: "teammate"
crates:
  - "teammate"
paths:
  - "docs/design/agent-teammates.md"
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/capabilities/jobs/digest.ts"
  - "packages/teammate/behavior/capabilities/jobs/file.ts"
  - "packages/teammate/behavior/capabilities/jobs/reports.ts"
  - "packages/teammate/behavior/capabilities/jobs/test/file.test.ts"
  - "packages/teammate/behavior/capabilities/later/index.ts"
  - "packages/teammate/behavior/capabilities/later/test/later.test.ts"
  - "packages/teammate/behavior/prompt/charter/owner.md"
  - "packages/teammate/behavior/prompt/charter/trust.md"
  - "packages/teammate/behavior/prompt/charter/who.md"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
  - "packages/teammate/eval/fixtures/browser.ts"
  - "packages/teammate/eval/world/self.ts"
  - "packages/teammate/skills/sign-up/guidance.md"
  - "packages/teammate/skills/sign-up/skill.ts"
  - "packages/teammate/skills/sign-up/test/sign-up.test.ts"
  - "packages/teammate/skills/versions.json"
severity: user-facing
source: written
---

# fix(teammate): keep a blocker back only when the owner's message was about something else

[#13443](https://github.com/macro-inc/macro/pull/13443), merged 2026-12-04.

## Symptom

After an owner answered a task's blocker (a phone number the site then
rejected), the teammate's word-for-word repeat of the blocker was not posted,
and the task went back to waiting on the old post with nothing said.

## Root cause

`report` in `later/index.ts` and `reported`/`endingOf` in `jobs/digest.ts`
compared a new blocker with every earlier report, so the same words after a
real answer were coalesced as a repeat. The charter also gave two meanings to
"can't be undone" and to routing around checks.

## Fix

A run keeps a blocker back only by passing `stillWaiting`, only for the
blocker the task was resumed from (now kept on the job as `answeredBlocker`),
and only before it reports anything else; any other blocker is posted. The
charter gives one meaning to "can't be undone and isn't yours alone", keeps
profiles private and passwords in the vault, and the sign-up skill takes
profile facts.

## How it was found

Code review of the teammate sign-up change, reading the composed charter in
the prompt snapshot.

## Prevention

`later.test.ts` covers an off-topic message, a reply in the old blocker's
thread, an answer arriving while a run ends, the flag after another report,
and the same words after a real answer; `file.test.ts` keeps the
resumed-from blocker; the sign-up skill test covers profile facts.

## Prior art

None found (no earlier postmortem or fix on teammate blocker reporting).
