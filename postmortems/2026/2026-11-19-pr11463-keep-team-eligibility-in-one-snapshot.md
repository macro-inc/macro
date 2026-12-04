---
pr: 11463
title: "fix(email): keep team eligibility in one snapshot"
date: 2026-11-19
area: "email"
crates:
  - "email"
paths:
  - "crates/email/AGENTS.md"
  - "crates/email/fixtures/email_crm_long_selected_thread.sql"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/selected_allowed.sql"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/selected_match.sql"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/selected_participants.sql"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/test/selected.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/team_scope/test/selected/participants.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/design/crm-selective-email-contribution.md"
severity: user-facing
source: backfilled
---

# fix(email): keep team eligibility in one snapshot

[#11463](https://github.com/macro-inc/macro/pull/11463), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

A Team email request could resolve contribution modes and check selected-rule discovery, then reopen its transaction for the General fallback page. A concurrent mode or live-source change could make that page use a policy the request never checked. The selected optimized reader also expanded the same thread's participants separately for inclusion and domain vetoes.

## Fix

- Keep General mode resolution, discovery and the scalar page in the original read-only repeatable-read snapshot. In-flight requests answer as of that snapshot; committed changes apply to the next request.
- Reuse one complete non-draft participant set for selected inclusion and domain vetoes. Deduplicate domains before suffix checks, preserving the previous veto cardinality. All-mail-only SQL and bindings are unchanged.
- Cover both General mode transitions, live-source changes after discovery, next-request withdrawal and thread exceptions, and an early inclusion followed by a late private participant. Cross-reader parity still includes the eligible teammate copy.
- Update the privacy/design documentation and email adapter guidance. No schema, index, rollout or activation changes.

The local all-feature email run finished with 1,772 passes and two parallel log-capture failures: `discovery_preserves_every_outcome_call_order_and_warning` and `best_effort_errors_keep_their_messages_fields_and_span`. Both pass alone in the same binary; the failures are missing captured warning/error events, with their production code and test helpers unchanged from main. The latter also failed in retained earlier full/parallel runs while serial runs passed. All 17 selected/parity regressions pass on the final SQL. No unrelated telemetry-test change is included; CI remains the merge gate.

The separate email API end-to-end workflow passed all provider shards, search and coverage. The browser workflow recorded 703 passes, two skips and no retry-only passes; its only two failures are the existing Gmail/Outlook Mail-badge cases in `notify.spec.ts:56` (missing `data-unread` at line 76). The five coverage-ledger failures all map to those same cases. Browser shards 2 and 3 passed, including the Outlook Sent-list case on its first attempt.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
