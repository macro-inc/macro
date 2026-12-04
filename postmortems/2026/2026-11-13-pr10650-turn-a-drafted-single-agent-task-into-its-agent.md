---
pr: 10650
title: "fix(routines): turn a drafted single agent task into its agent step"
date: 2026-11-13
area: "routines"
crates:
  - "scheduled_action"
  - "sdk"
paths:
  - "crates/scheduled_action/AGENTS.md"
  - "crates/scheduled_action/src/domain/drafts.rs"
  - "crates/scheduled_action/src/domain/drafts/test.rs"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/README.md"
  - "packages/sdk/src/entities/routines/namespace.ts"
  - "packages/sdk/src/entities/routines/routine.ts"
severity: user-facing
source: backfilled
---

# fix(routines): turn a drafted single agent task into its agent step

[#10650](https://github.com/macro-inc/macro/pull/10650), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

The drafting eval (`crates/scheduled_action/bench`) found this correctness
bug. A routine draft's session hands its routine back by checking it with
`macro.routines.check`. Sometimes it writes the routine as the older single
agent task (`prompt`, `userPrompt`, `model`). The SDK still accepts that
form, and three of the four `routines.create` examples showed it. The check
passes, but the drafter only read `steps`, so the person got "Couldn't draft
that routine. Please try again." for a routine that was fine.

The failing case is `once-budget-reminder`, a one-time reminder for
tomorrow at 3 pm. It failed in the eval of main against
https://github.com/macro-inc/macro/pull/10606 and
https://github.com/macro-inc/macro/pull/10614 (20 cases, 2 rounds a side).
It was main's only draft with no routine (1 of 40), and its session had
checked a passing single agent task. The same case drafted fine in the
other three attempts, so the failure depends on which form the model picks.

## Fix

- `scheduled_action` drafts:
  - `task_steps` turns a checked single agent task into one agent step
    (`RoutineProgram::from_task`) holding its prompt and user prompt, when
    that step passes a program's rules (`validate`). The draft then
    continues as steps.
  - A task that breaks those rules, or declares apps (`mcp_servers`),
    still fails the draft, and now reports
    what the session created, like every other failed draft. A draft holds
    only steps, so a converted task's apps would be lost without a word.
  - The `routine.draft` span records `routine.draft.agent_task`: whether a
    task without steps became one.
- SDK:
  - The `routines.create` examples use an Ask AI step instead of the single
    agent task. Agents copy these examples, which is where the drafts'
    single agent tasks came from.
  - The method's first sentence leads with `steps` and says the older form
    is still accepted, and `AgentRoutineOptions` points new routines at
    `StepsRoutineOptions`.
  - The README's routine example now uses steps too. Its cron had 5 fields,
    which the server rejects; it now has 6.
  - Only comments and docs change. Code mode generates its type
    declarations without comments, so the SDK fingerprint that saved
    routines were checked against doesn't change.
- Docs: `crates/scheduled_action/AGENTS.md` and `packages/sdk/AGENTS.md`.

Each new test fails without its fix:

- Without the drafter change,
  `a_draft_of_a_single_agent_task_becomes_its_agent_step` gets the same
  "Couldn't draft that routine" answer the eval saw.
- Without the created-items change,
  `a_draft_of_a_single_agent_task_a_program_would_refuse_fails` gets no
  created items.
- Without the apps check,
  `a_draft_of_a_single_agent_task_with_apps_fails` gets a drafted routine
  with the step and no apps.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
