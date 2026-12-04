---
pr: 13348
title: "fix(crm): record Stop sharing from Settings in the sharing history"
date: 2026-12-03
area: "crm"
crates:
  - "crm"
  - "email_service"
  - "soup"
paths:
  - ".sqlx/query-1d0b562fa000db73a52e7ea487f57670df59a0ce4a5c6938b4035ca427cd43bd.json"
  - ".sqlx/query-b5dc53a1717e9ee259cd4ce3ca7288929a4800e5f4a58ce2de09cac60c876da6.json"
  - ".sqlx/query-bbd8ac56575257edd0f54de90aeca38f589e809428911d46d5652db887f85ba9.json"
  - ".sqlx/query-f5278b33069bc8fa3a161f20332e77fa3545d085273df4def103909c626315aa.json"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/domain/email_policy_api.rs"
  - "crates/crm/src/domain/email_privacy.rs"
  - "crates/crm/src/domain/service/email_privacy.rs"
  - "crates/crm/src/domain/service/test.rs"
  - "crates/crm/src/inbound/axum_extractors/test.rs"
  - "crates/crm/src/inbound/axum_router/email_policy.rs"
  - "crates/crm/src/inbound/axum_router/email_privacy.rs"
  - "crates/crm/src/outbound/companies_repo/email_privacy.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_policy.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_policy/api/authority.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_policy/api/preview.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_policy/history.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy/http.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy/interaction_parity.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy/linked_personal.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy/thread_exclusions.rs"
  - "crates/crm/src/outbound/companies_repo/test/helpers.rs"
  - "crates/crm/src/outbound/companies_repo/test/personal_emails.rs"
  - "crates/crm/src/outbound/companies_repo/test/population_lifecycle.rs"
  - "crates/crm/src/outbound/companies_repo/test/selected_email_policy.rs"
  - "crates/soup/src/domain/service/tests/crm_association.rs"
  - "services/email_service/src/outbound/backfill_jobs/outbox/crm/test.rs"
severity: user-facing
source: backfilled
---

# fix(crm): record Stop sharing from Settings in the sharing history

[#13348](https://github.com/macro-inc/macro/pull/13348), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Stop sharing in Settings → CRM goes through the privacy change's consent setter (`PUT /crm/email-privacy`, `set_consent` with `enabled: false`). That setter only cleared the consent. It wrote nothing to the owner's sharing history, so the history showed sharing as still on, or missed the stop. The sharing policy API's withdrawal writes a `withdrawn` entry, and an admin's stop writes `stopped_by_admin`. The Settings path now records the same `withdrawn` entry as the policy API.

## Fix

```
PUT /crm/email-privacy {set_consent, enabled: false}
  actor from the route's authorization     member in their own session, agent, or API
                                           (same rule as the policy route)
  team privacy lock                        unchanged
  SELECT policy_version … FOR NO KEY UPDATE   the consent row, before the stop
  UPDATE crm_email_consent SET enabled = FALSE … RETURNING …   unchanged predicate
  version moved?                           the version trigger bumps it only when sharing was on
    yes → INSERT withdrawn audit entry     actor, agent, session, mode, rule revision
    no  → nothing (stopping again records nothing)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/soup/src/domain/service/tests/crm_association.rs`

## Prior art

_not recorded_
