---
pr: 14587
title: "fix(teammate): try every way to read an attachment, and say what was tried"
date: 2026-12-07
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/chat/DESIGN.md"
  - "packages/teammate/behavior/capabilities/chat/attachment-fetch.ts"
  - "packages/teammate/behavior/capabilities/chat/attachment.ts"
  - "packages/teammate/behavior/capabilities/chat/index.ts"
  - "packages/teammate/behavior/capabilities/chat/macro.ts"
  - "packages/teammate/behavior/capabilities/chat/reply.md"
  - "packages/teammate/behavior/capabilities/chat/test/attachment.test.ts"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
  - "packages/teammate/eval/fixtures/index.ts"
  - "packages/teammate/eval/fixtures/macro.ts"
  - "packages/teammate/eval/test/eval.test.ts"
  - "packages/teammate/eval/world/chat.ts"
  - "packages/teammate/eval/world/state.ts"
  - "postmortems/2026/2026-12-07-pr14587-try-every-way-to-read-an-attachment-and-say-what-was-tried.md"
severity: user-facing
source: written
---

# fix(teammate): try every way to read an attachment, and say what was tried

[#14587](https://github.com/macro-inc/macro/pull/14587), merged 2026-12-07.

## Symptom

A teammate asked about a screenshot in its owner's DM left the message unanswered for about 20 minutes: its reply run's script, and then the script of the run that picks up an unanswered reply, each hung for the full 10-minute script timeout. It then said only that it couldn't open the screenshot.

## Root cause

`download()` in `chat/attachment-fetch.ts` aborted the fetch at 60 s, but `macro.images.download` first awaits the SDK's auth headers (`fetchAs` in the SDK client), which no deadline covered; the other SDK reads on the path (file type, extracted text, export URL) had none either. A read that failed threw, so nothing else was tried, and the killed script left no span saying which call hung.

## Fix

Every read has a deadline that covers all of it (a download 60 s, auth headers included; other reads 20 s) and is a `chat.attachment.fetch` span per way tried. An image that fails to download has its file record read and is downloaded once more; a file whose extracted text fails falls back to its stored file. When all fail, the result is `not_viewable` with why and `tried`, and the reply prompt asks the teammate to use what else it has and say what it tried.

## How it was found

An owner reported a stalled teammate on dev; its traces showed two capability scripts each running the full 10-minute script timeout with no spans below them.

## Prevention

Tests in `chat/test/attachment.test.ts`: a download whose request never starts is stopped at its deadline; an image is downloaded again after its record says it was uploaded, an image never uploaded is said so, and an image Macro won't hand over through the real relay says each way tried. Eval fixture `chat-attachment-unreachable`.

## Prior art

- [#13542](https://github.com/macro-inc/macro/pull/13542): same path; added the 60 s download deadline after a 401, tested through the real relay, but the deadline left the auth-header await outside it.
- [#12845](https://github.com/macro-inc/macro/pull/12845): added viewing attachments; the image read had no overall deadline from the start.
- [#13370](https://github.com/macro-inc/macro/pull/13370): a timed-out script left no trace of the step that hung; spans of a killed script are being fixed in a separate PR.
