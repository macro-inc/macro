---
pr: 13903
title: "fix(teammate): read the voice setting where the next call reads it"
date: 2026-12-04
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/about/context.ts"
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/capabilities/settings/context.ts"
  - "packages/teammate/behavior/capabilities/settings/index.ts"
  - "packages/teammate/behavior/capabilities/settings/test/settings.test.ts"
  - "packages/teammate/behavior/events/handlers/about.ts"
  - "postmortems/2026/2026-12-04-pr13903-read-the-voice-setting-where-the-next-call-reads-it.md"
severity: user-facing
source: written
---

# fix(teammate): read the voice setting where the next call reads it

[#13903](https://github.com/macro-inc/macro/pull/13903), merged 2026-12-04.

## Symptom

After a voice change, `mySettings` and the About section of each wake could name the old voice while the next call spoke with the new one.

## Root cause

Macro commits `config/voice.json` to the remote's main, and the checkout only gets it at its next pull. Calls read it there (`currentVoiceFile`); settings and About read the checkout, and settings' comment claimed it read the voice as calls do.

## Fix

Settings and About read `config/voice.json` on the remote's main as last fetched (`git show refs/remotes/origin/main:config/voice.json`, no network, so no fetch per wake). A ref without the file is the default voice; a ref that can't be read falls back to the checkout's copy on a failed `agent.settings.voice_read` span and as a `problem` from `mySettings`. Calls' own `currentVoiceFile` still falls back to the checkout silently; that lives in `calls/` and is left for its owners.

## How it was found

Code reading (a TypeScript slop audit of the teammate runtime).

## Prevention

`settings/test/settings.test.ts`: with the fetched remote's main ahead of the checkout, `mySettings` reports the remote's voice; with no fetched ref it reports the checkout's and says why.

## Prior art

None found. #13786 added the voice setting and #13543 `setVoice`, which is where the checkout read came from.
