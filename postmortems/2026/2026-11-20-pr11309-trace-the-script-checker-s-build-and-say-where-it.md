---
pr: 11309
title: "fix(starter-agent): trace the script checker's build and say where it is made"
date: 2026-11-20
area: "starter-agent"
crates:
  - "starter-agent"
paths:
  - "packages/starter-agent/ENGINEERING.md"
  - "packages/starter-agent/index.ts"
severity: user-facing
source: backfilled
---

# fix(starter-agent): trace the script checker's build and say where it is made

[#11309](https://github.com/macro-inc/macro/pull/11309), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Follow-ups from the review of #11295:
- The comment on the lazy checker said the first script makes it. In fact scripts are checked in their own `cli.ts exec` process, and the agent's process makes its checker on its first `describe`.
- The build (loading TypeScript and reading the agent's code) had no span.
- A broken `tsconfig.json` no longer fails a boot, so it is never rolled back, and the engineering notes didn't say so.

## Fix

- `index.ts`: the build runs in an `agent.script_checker.build` span with `agent.script_checker.outcome` (`built` or `failed`). A failed build is still retried by the next call. The comment names both places the checker is made.
- `ENGINEERING.md`: a broken tsconfig fails each script and `describe` until it is fixed, isn't rolled back, and `bun run check` catches it before a land.


Task: https://macro.com/app/task/01a1f652-614e-7443-893b-910826de5ab4


Macro: MACRO-6209

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
