---
pr: 11819
title: "fix(email-focus): answer an ungrounded due date as rejected, not unavailable"
date: 2026-11-22
area: "email-focus"
crates:
  - "email_focus_worker"
  - "universal_input"
paths:
  - "crates/universal_input/AGENTS.md"
  - "crates/universal_input/eval/README.md"
  - "crates/universal_input/examples/thread_due_date_eval.rs"
  - "crates/universal_input/src/domain/temporal/thread_due_date.rs"
  - "crates/universal_input/src/domain/temporal/thread_due_date/test.rs"
  - "docs/runbooks/email-focus.md"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/ConfigMap-grafana-dashboards-macro-email-focus.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/Deployment-grafana.yaml"
  - "infra/stacks/observability/nixos/grafana-provisioning/email-focus-dashboard.nix"
  - "services/email_focus_worker/src/metrics.rs"
  - "services/email_focus_worker/src/outbound/harness_due_dates.rs"
  - "services/email_focus_worker/src/outbound/harness_due_dates/test.rs"
severity: user-facing
source: enriched
---

# fix(email-focus): answer an ungrounded due date as rejected, not unavailable

[#11819](https://github.com/macro-inc/macro/pull/11819), merged 2026-11-22.

## Symptom

Email Focus counted invalid model due-date answers as service failures and raised failure metrics.

## Root cause

A deadline or closure unsupported by thread evidence caused `resolve_due_date` to return an extraction error that the harness surfaced as HTTP 503.

## Fix

Return a successful rejected result with no dates and usage in `thread_due_date.rs`. Record it separately in `harness_due_dates.rs` and add the rejection metric to the dashboard.

## How it was found

Reviewing the recent due-date failures showed many were completed model answers with unsupported citations.

## Prevention

Add rejected-answer tests in `universal_input/src/domain/temporal/thread_due_date/test.rs` and `email_focus_worker/src/outbound/harness_due_dates/test.rs`.

## Prior art

None found.
