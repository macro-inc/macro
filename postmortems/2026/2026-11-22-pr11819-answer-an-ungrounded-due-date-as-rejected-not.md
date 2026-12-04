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
source: backfilled
---

# fix(email-focus): answer an ungrounded due date as rejected, not unavailable

[#11819](https://github.com/macro-inc/macro/pull/11819), merged 2026-11-22.

## Symptom

_not recorded_

## Root cause

The Email Focus due-date failure rule was counting answers the model gave as failures. Most of the due-date failures in the last three days were not outages. The model answered, but a deadline or closure cited a message or text the thread doesn't have. `resolve_due_date` refuses such an answer (`InputError::Extraction`), and the harness answered 503. The worker counted a 503 as a `DueDateFailures` and the thread got no date.

Asking again would not help. The model runs at temperature 0, so the same mail gets the same answer. The thread already ends up with no date, which is the right outcome for an answer nothing in it can be trusted. The one wrong part is calling it a failure.

## Fix

```
harness  resolve_due_date(facts)  Err  ->  before: 503, no usage
                                       ->  after:  200 { due_on: null, event_on: null, usage, rejected: true }
worker   503                ->  DueDateFailures (alerted)
         200 rejected:true  ->  DueDateRejected (charted), no dates, usage and cost counted
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
