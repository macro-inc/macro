---
pr: 9235
title: "fix(macrod): stop native Herdr sessions showing as working after the turn ends"
date: 2026-10-30
area: "macrod"
crates:
  - "claude_fold"
  - "coding_agent_worker"
  - "folds"
paths:
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
  - "crates/folds/claude_fold/src/lib.rs"
  - "crates/folds/claude_fold/src/test.rs"
severity: user-facing
source: backfilled
---

# fix(macrod): stop native Herdr sessions showing as working after the turn ends

[#9235](https://github.com/macro-inc/macro/pull/9235), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Native Herdr sessions often showed as working in the Agents list after the
TUI had gone idle. The list dot reads `agent_session.turn_state`, which comes
from the server fold. For turns started in the TUI, the fold's only end
signal is the native transcript, and two gaps kept those turns open:

1. `claude_fold` read every text `user` line as a typed prompt. Claude Code
   also writes its own events as user lines: skill and system reminders,
   peer messages, compaction summaries, local slash command echoes
   (`/model`, `/clear`), and the `[Request interrupted by user]` marker.
   Each one opened a turn that no `end_turn` ever closed.
2. A turn the transcript never closes (a CLI closed mid-turn, a prompt never
   answered, a CLI event nothing answers) had no fallback. Macro prompts
   already settle such turns on Herdr's idle status; the background observer
   for TUI turns did not.

I replayed 141 finished local Claude transcripts through the old and new
translations and the agent fold: 20 ended with a turn still running before
the change, 4 after the first commit. The remaining 4 have no end recorded in
the transcript at all; the observer fallback covers those.

## Fix

```
TUI transcript ──claude_fold──▶ session/update ─▶ server fold ─▶ turn_state ─▶ list dot
                  │ skips CLI bookkeeping lines
                  │ interrupt marker → turn_complete(cancelled)
macrod observer ──┘ turn open + Herdr idle ×3 + 3 s quiet → turn_complete(finished)
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
