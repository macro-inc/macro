---
pr: 14588
title: "fix(teammate): a stalled reply never shows the owner runtime wording or hangs on an image"
date: 2026-12-07
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/chat/DESIGN.md"
  - "packages/teammate/behavior/capabilities/chat/attachment.ts"
  - "packages/teammate/behavior/capabilities/chat/image.ts"
  - "packages/teammate/behavior/capabilities/chat/context.ts"
  - "packages/teammate/behavior/capabilities/chat/prompt.ts"
  - "packages/teammate/behavior/capabilities/chat/rescue-label.md"
  - "packages/teammate/behavior/capabilities/chat/test/attachment.test.ts"
  - "packages/teammate/behavior/events/handlers/later.ts"
  - "packages/teammate/index.ts"
severity: user-facing
source: written
---

# fix(teammate): a stalled reply never shows the owner runtime wording or hangs on an image

[#14588](https://github.com/macro-inc/macro/pull/14588).

## Symptom

On dev, a teammate didn't answer an owner's DM for about 20 minutes. After
10 minutes the owner got "Still on \"answer a conversation a reply run left
unanswered\", but I haven't made visible progress in 10 minutes…".

## Root cause

The reply run's capability script ran the full 10-minute script timeout and
was killed, so the wake failed and the DM stayed unanswered. The rescue
job's script hung the same way. Neither left any spans past its type check:
a script process killed at its limit never exports its spans. The DM carried
an image. Fetching it is capped at 60 s, but fitting it is not. On the
computer, sharp is the WebAssembly build on worker threads, and nothing
bounded it. That is the likeliest hang. The script text isn't in telemetry,
so it is unconfirmed.

The quiet watchdog says a job's label to whoever waits. The rescue job's
label was the runtime's own description, so the owner read it.

## Fix

- The rescue job's name is person-facing Markdown: "reply to your message".
- The image fit is bounded at 30 s. A timeout returns its own refusal reason
  and trace outcome.
- A script's span names the functions it imports, so a killed script still
  says what it was waiting on.

## How it was found

The owner reported it. The traces showed the reply wake and the rescue
wake each running one script for 10m05s with nothing traced in between, and
the quiet check posting the notice.

## Prevention

- Tests pin the rescue job's name and the notice it produces.
- A never-finishing fit reports a timeout, and a decode failure reports
  `undecodable`.
- Every await a script makes on something outside it needs a bound shorter
  than the script's own limit.
- Every label a job carries is said to people.

## Prior art

- [#14587](https://github.com/macro-inc/macro/pull/14587): bounded attachment
  reads and recorded what each fetch tried. Image fitting has its own deadline.
- #13542: added viewing attached images. It capped the download but not the
  fit.
- #14379: an owner DM showed an internal message id. Same lesson: owner text
  comes from tested templates, never runtime wording.
