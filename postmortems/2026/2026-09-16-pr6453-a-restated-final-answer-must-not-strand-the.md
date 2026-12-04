---
pr: 6453
title: "fix(cursor): a restated final answer must not strand the session"
date: 2026-09-16
area: "cursor"
crates:
  - "cursor_cloud_agents"
paths:
  - "crates/cursor_cloud_agents/src/domain/journal.rs"
  - "crates/cursor_cloud_agents/src/domain/journal/test.rs"
severity: user-facing
source: backfilled
---

# fix(cursor): a restated final answer must not strand the session

[#6453](https://github.com/macro-inc/macro/pull/6453), merged 2026-09-16.

## Symptom

_not recorded_

## Root cause

Cursor's final `result` text **restates** the answer rather than continuing it, and the restatement is not the text it streamed. In both cases it had dropped an inline image. Diffing the captured stream against the final text gives exactly one deletion each:

```
run-b4fc9c23   -\n\n
run-c2b2bf17   -\n\n
```

`ReplayMachine::event` required the final text to be a prefix-extension of the captured stream and returned an error otherwise.

That error was permanent, because **capture appends before it projects**:

1. The frame was written to Postgres, then projected. Projection failed.
2. `capture` set `capture_failed` and cleared `ready_for_sync`. On the mirrored run the error was swallowed by the sweep as "could not mirror cursor.com runs", with no reload asked of the client.
3. The frame stayed in the journal. Every later `session/load` replayed it, hit the same divergence, and failed the same way, so the session could never mark itself ready again.

On the first occurrence a prompt arrived while the mirror still held the turn gate, waited 3.8s for it, then read the cleared flag and failed. Traces `6084ac7084c4ff3320385cdaa0bfd2a0` (the failing turn) and `d06f9f6638574c765426c772f8f0a1bf` (the mirror that poisoned it).

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

`cargo test -p cursor_cloud_agents` — 146 pass. New coverage for a final text with the streamed image dropped, over both `src` shapes seen in production, and for a restatement that also adds text. Two tests that encoded the old fatal contract were updated.

Both production texts were pulled from the journal and diffed to confirm the image deletion is the only difference in each.

`cargo clippy -p cursor_cloud_agents --all-targets` clean, `cargo fmt --all -- --check` clean, `cargo x deps --check` and `cargo x kafka-topics --check` clean.

Not exercised in a browser: the change is in backend projection with no user-visible surface of its own.

## Prior art

_not recorded_
