---
pr: 13901
title: "fix(teammate): record a bad config/behavior.json on every settings read"
date: 2026-12-04
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/settings/context.ts"
  - "packages/teammate/behavior/capabilities/settings/registry.ts"
  - "packages/teammate/behavior/capabilities/settings/test/settings.test.ts"
  - "postmortems/2026/2026-12-04-pr13901-record-a-bad-config-behavior-json-on-every-settings-read.md"
severity: user-facing
source: written
---

# fix(teammate): record a bad config/behavior.json on every settings read

[#13901](https://github.com/macro-inc/macro/pull/13901), merged 2026-12-04.

## Symptom

A hand edit that left a value in `config/behavior.json` invalid (`"showTyping": "no"`) put that setting back to its default, which is on, and only a call or `mySettings` said so: the chat typing indicator, the mailbox's unanswered-mail report and the browser's key delay read the default with no trace of why.

## Root cause

`readBehavior` returns the settings plus a `problem`, but the chat, mailbox and browser readers took `settings` alone, so the `problem` reached only calls (`call.settings_invalid`) and `mySettings`. Its fallback to `defaultSettings` when the kept values failed to parse could never run, which hid that the per-key fallback is total.

## Fix

The settings context's `behaviorSettings.read` runs on its own span, `agent.settings.behavior_read`, which records `agent.settings.problem`, the keys that fell back (`agent.settings.invalid`) and fails with `settings_invalid`, so the chat, mailbox and About reads show the bad edit in their traces (the browser builds its own settings ports and is left for a follow-up). `readBehavior` returns those keys and parses the kept values with `parse`, dropping the unreachable branch.

## How it was found

Code reading (a TypeScript slop audit of the teammate runtime).

## Prevention

`settings/test/settings.test.ts`: a read of an invalid file records the fallen-back keys and fails its span; a valid one records no problem.

## Prior art

None found. #13556 introduced `readBehavior`'s default-plus-`problem` contract; only calls honoured it.
