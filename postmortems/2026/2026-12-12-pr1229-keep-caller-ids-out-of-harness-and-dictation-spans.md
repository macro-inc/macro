---
pr: 1229
title: "fix(harnesses): keep caller ids out of harness and dictation spans"
date: 2026-12-12
area: "harnesses"
crates:
  - "harnesses_core"
  - "dictation_core"
  - "dictation_inbound"
paths:
  - "crates/ai/cloud_agents/harnesses/core/src/service.rs"
  - "crates/ai/primitives/dictation/core/src/service.rs"
  - "crates/ai/primitives/dictation/inbound/src/axum_router.rs"
  - "crates/ai/primitives/dictation/inbound/src/axum_router/test.rs"
  - "postmortems/2026/2026-12-12-pr1229-keep-caller-ids-out-of-harness-and-dictation-spans.md"
severity: user-facing
source: written
---

# fix(harnesses): keep caller ids out of harness and dictation spans

[#1229](https://github.com/macro-inc/macro-internal/pull/1229), opened 2026-12-12.

## Symptom

The cloud agent harness service spans (pairing approval, listing, team
access, residents, patch, delete, authorize, hosted pairing and harness
creation) exported the caller's email address as `caller` or `created_by`.
The `dictation.request` and `dictation.transcribe` spans exported it as
`user_id`.

## Root cause

A `MacroUserIdStr` prints the email address by `Display`, and the spans named
it as a field (`caller = %caller`, `created_by = %req.created_by`,
`user_id = %user`); the dictation extractor also recorded it on the request
span.

## Fix

Drop those fields, skip the `caller` argument, and stop recording `user_id`.
The request span already carries the opaque `auth.principal_id`.

## How it was found

A security audit of spans against `.agents/rules/observability.md`.

## Prevention

`dictation_spans_carry_no_user_email` sends a transcription through the
router and the real dictation service and fails on any span field holding an
`@`. The ast-grep rules `rust-span-no-user-id` and
`rust-instrument-skips-user-id` (#1208) cover the shapes; these crates can
leave their ignores once it merges.

## Prior art

- [#1217](https://github.com/macro-inc/macro-internal/pull/1217): the same fix in agent session, egress and memory spans.
- [#1213](https://github.com/macro-inc/macro-internal/pull/1213): the same fix in AI billing spans.
- [#1208](https://github.com/macro-inc/macro-internal/pull/1208): the same fix in agent tool and skill spans, and the ast-grep rules.
