---
pr: 11630
title: "fix(macrod): show npm's whole error paragraphs when an adapter install fails"
date: 2026-11-20
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/src/tui/agent_catalog/npm_adapter.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/test.rs"
severity: user-facing
source: backfilled
---

# fix(macrod): show npm's whole error paragraphs when an adapter install fails

[#11630](https://github.com/macro-inc/macro/pull/11630), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

When an agent adapter's `npm install` fails, macrod's Quickstart shows a one-line summary of npm's error. It kept npm's first three error lines. The most common macOS failure is a root-owned npm cache (EACCES). In that case npm writes two wrapped prose paragraphs before its fix, so the summary showed half a sentence and dropped the `sudo chown -R ...` line the user needs. npm's update notice, printed between its error lines, could also count as a reason.

Macro task: https://macro.com/app/task/01a1c6ba-5c5f-71e5-966f-c0eb64915f26

## Fix

- `failure_summary` groups npm's error lines into paragraphs. npm separates them with a bare `npm error` line, or, in a titled section such as `npm error 404`, with a line that holds only the title. Each paragraph's wrapped lines are joined into one sentence, and the title npm repeats on every line (`notarget`, `404`, `network`) is dropped. A title must be one lowercase or uppercase token, so prose words are never dropped.
- `npm notice` and `npm warn` lines are skipped.
- The cap is now three paragraphs, with metadata (`code`, `path`, ...) last. Metadata lines close a paragraph, and each paragraph is clipped at 300 characters, so a failing install script can't fill the status line. The full stderr is still in the warning log.
- New tests: E404, ENOTFOUND, metadata and prose edge cases, and a clipped install-script failure.
- New test: npm 11's real EACCES output, captured on macOS 14, now keeps the chown fix. The ETARGET test's expected text changes to the joined form and now includes `code ETARGET`.

Macro: MACRO-5104

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
