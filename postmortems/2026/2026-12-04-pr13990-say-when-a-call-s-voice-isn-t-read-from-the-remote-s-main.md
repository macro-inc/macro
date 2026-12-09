---
pr: 13990
title: "fix(teammate): say when a call's voice isn't read from the remote's main"
date: 2026-12-04
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/calls/DESIGN.md"
  - "packages/teammate/behavior/capabilities/calls/context/voice.ts"
  - "packages/teammate/behavior/capabilities/calls/test/voice-file.test.ts"
  - "packages/teammate/behavior/capabilities/calls/voice-file.ts"
  - "packages/teammate/behavior/capabilities/settings/context.ts"
  - "postmortems/2026/2026-12-04-pr13990-say-when-a-call-s-voice-isn-t-read-from-the-remote-s-main.md"
severity: user-facing
source: written
---

# fix(teammate): say when a call's voice isn't read from the remote's main

[#13990](https://github.com/macro-inc/macro/pull/13990), merged 2026-12-04.

## Symptom

A call could speak with an old voice after a voice change, and nothing (no span, no log line) said the voice had come from the checkout instead of the remote's main.

## Root cause

`currentVoiceFile` swallowed every failure of the fetch or `git show` (non-zero exit or a throw) and returned the checkout's `config/voice.json`. Settings and About had their own copy of the read and of the git setup (`voiceGit`), fixed separately in #13903, so the two paths had already drifted.

## Fix

One reader, `readVoiceFile` in `calls/voice-file.ts`: calls fetch first, settings and About read the remote's main as last fetched. It runs on an `agent.voice_read` span with `agent.voice.fetch` and `agent.voice.source`. A failed fetch reads the remote's main as last fetched and fails the span `fetch_failed`. An unreadable ref reads the checkout and fails it `remote_unread`. Either returns a `problem`: `mySettings` reports it and a call writes it to stderr. A fetched main without the file is the default voice for calls too. Settings' span was renamed from `agent.settings.voice_read`. The one `voiceGit` lives beside the reader.

## How it was found

Code reading (a TypeScript slop audit of the teammate runtime); #13903 left this half for calls.

## Prevention

`calls/test/voice-file.test.ts` records the span for each path: fetched, as last fetched, failed fetch, and no remote. Settings and calls now share the one reader, so a fix to it reaches both.

## Prior art

- #13903 (`2026-12-04-pr13903-read-the-voice-setting-where-the-next-call-reads-it.md`): the same silent fallback in settings and About, fixed with a span and a `problem`; it named this calls path as left over.
- #13901 (`2026-12-04-pr13901-record-a-bad-config-behavior-json-on-every-settings-read.md`): a problem one reader returned never reached the others' traces. Record it in the shared read, not in each caller.
