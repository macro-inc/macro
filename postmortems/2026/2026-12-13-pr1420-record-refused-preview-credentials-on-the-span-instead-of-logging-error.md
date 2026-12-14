---
pr: 1420
title: "fix(agent-preview): record refused preview credentials on the span instead of logging ERROR"
date: 2026-12-13
area: "agent-preview"
crates:
  - "agent_preview_outbound"
paths:
  - "crates/ai/sessions/agent_preview/outbound/src/postgres.rs"
  - "crates/ai/sessions/agent_preview/outbound/src/postgres/test.rs"
  - "postmortems/2026/2026-12-13-pr1420-record-refused-preview-credentials-on-the-span-instead-of-logging-error.md"
severity: internal
source: written
---

# fix(agent-preview): record refused preview credentials on the span instead of logging ERROR

[#1420](https://github.com/macro-inc/macro-internal/pull/1420).

## Symptom

About 855 production ERROR logs in 12 hours of "preview access denied" from
the preview repository's `claim` span, in bursts of one every few seconds.

## Root cause

`PgPreviewRepository::claim` and `authenticate` carried `err` on
`#[tracing::instrument]`, so every `PreviewError::Denied` (an unknown, spent or
expired credential) logged at ERROR. A sandbox retrying `ssh -R` with a
single-use credential it already spent hits this until the preview expires.
PR 1286 removed `err` only from the service's `authenticate_ssh`.

## Fix

Both repository methods drop `err` and record `outcome` (`ok`, `denied`,
`failed`) on their span; a failure other than a refusal still logs at ERROR.

## How it was found

Production log volume by span after PR 1286 shipped.

## Prevention

`refused_credentials_do_not_log_at_error` in the outbound Postgres tests: a
denied claim and a denied ticket log nothing at ERROR (failed before the
change), and a closed pool still logs at ERROR.

## Prior art

PR 1286 (`2026-12-12-pr1286-log-missing-templates-tool-access-refusals-and-refused-preview-ssh-at-info.md`)
moved the same refusal off ERROR in the service layer but missed the
repository's own `err` spans. Lesson: when removing `err` for a refusal, check
every instrumented layer the refusal passes through.
