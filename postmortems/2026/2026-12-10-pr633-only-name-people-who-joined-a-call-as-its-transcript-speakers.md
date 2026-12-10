---
pr: 633
title: "fix(calls): only name people who joined a call as its transcript speakers"
date: 2026-12-10
area: "calls"
crates:
  - "call"
paths:
  - ".sqlx/query-62ba05c27331a5c026a5fb705c6fd46e7c4a982035ce824815448e2df8eec1d4.json"
  - ".sqlx/query-a1ae6a4d3ee9d69b82d3b4d1afc01425c2925e38c691a491739c4094aafb67a9.json"
  - "crates/comms/call/core/src/ports.rs"
  - "crates/comms/call/core/src/service.rs"
  - "crates/comms/call/outbound/src/pg_call_repo.rs"
  - "crates/comms/call/outbound/src/pg_call_repo/test.rs"
  - "postmortems/2026/2026-12-10-pr633-only-name-people-who-joined-a-call-as-its-transcript-speakers.md"
severity: user-facing
source: written
---

# fix(calls): only name people who joined a call as its transcript speakers

[#633](https://github.com/macro-inc/macro-internal/pull/633).

## Symptom

A call's transcript and notes showed a teammate as a speaker, with their name and avatar on some rows, although that teammate was neither invited to nor in the call.

## Root cause

After a call is archived, an LLM relabels transcript rows with Macro user ids (`generate_and_persist_custom_speakers`). Its candidates came from `get_call_participants_with_team_members`: the participants plus every member of every team a participant belongs to. The model could pick any of them, and the parser only checked that the pick was a candidate, so a teammate who never joined could be stored as a row's `custom_speaker` and shown and summarized as a speaker.

## Fix

The candidate query (`get_call_speaker_candidates`) returns only the Macro users recorded in `call_record_participants`, the people who joined the call. A teammate who spoke through someone else's device without joining is no longer attributed; that is intended, since nobody outside the call may be named. Records already archived keep their stored speakers.

## How it was found

A user report with a screenshot of the transcript. The labeled rows are `custom_speaker` overrides; reading the attribution path led to the team-wide candidate query. Production traces were not reachable at the time, so the diagnosis rests on the code and the screenshot.

## Prevention

The repository test adds a teammate who shares the participants' team but never joined and asserts it is not a candidate; it fails on the old query.

## Prior art

- [#3397](https://github.com/macro-inc/macro/pull/3397) introduced the AI speaker attribution and the team-wide candidate list.
- [2026-05-11-pr3179-call-transcription-voice.md](2026-05-11-pr3179-call-transcription-voice.md): adjacent (consistent voice ids per diarized speaker), not this bug.
