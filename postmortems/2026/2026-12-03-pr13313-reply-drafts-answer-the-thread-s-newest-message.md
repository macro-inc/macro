---
pr: 13313
title: "fix(suggestions): reply drafts answer the thread's newest message"
date: 2026-12-03
area: "suggestions"
crates:
  - "sdk"
  - "suggestions"
paths:
  - "crates/suggestions/src/domain/prompt.md"
  - "crates/suggestions/src/domain/prompt.rs"
  - "packages/sdk/src/entities/email/thread.ts"
severity: user-facing
source: enriched
---

# fix(suggestions): reply drafts answer the thread's newest message

[#13313](https://github.com/macro-inc/macro/pull/13313), merged 2026-12-03.

## Symptom

Suggested reply drafts could appear beneath an older email, and suggestion research could treat that email as the latest one.

## Root cause

Examples in `suggestions/src/domain/prompt.md` selected the last item from `thread.messages()`, whose default page is newest first.

## Fix

Select the first message in the research and reply examples. Update the draft recipient handling and document the ordering on the SDK thread method.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
