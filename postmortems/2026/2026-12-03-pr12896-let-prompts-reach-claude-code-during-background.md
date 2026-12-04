---
pr: 12896
title: "fix(macrod): let prompts reach Claude Code during background shells"
date: 2026-12-03
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
severity: user-facing
source: backfilled
---

# fix(macrod): let prompts reach Claude Code during background shells

[#12896](https://github.com/macro-inc/macro/pull/12896), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

In macrod's Herdr mode, a Claude Code session that left a background command
running (a dev server, a CI watch) could not be reached from Macro. Claude Code
keeps reporting `working` to Herdr after its turn ends while a background shell
runs, and macrod read that as a turn in progress: Macro's prompts were held
until the background command exited, with no sign in Macro. The same status
made a Stop press Escape up to three times, and an Escape at an idle Claude Code
prompt opens its rewind menu.

Task: https://macro.com/app/task/01a22e2d-0253-7501-84ff-bd1ea2935af1

## Fix

The native transcript already records turn boundaries. macrod now keeps where
the transcript leaves the native turn and only treats `working` as a running
turn while the transcript has not recorded its end. The status message text is
never read.

```
herdr status   transcript turn   Macro prompt
working        open              waits (mid-turn)
working        ended             typed now (background work only)
blocked        any               waits (dialog)
idle / done    any               typed now
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
