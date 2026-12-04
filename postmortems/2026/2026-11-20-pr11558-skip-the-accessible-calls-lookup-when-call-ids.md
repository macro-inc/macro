---
pr: 11558
title: "fix(search): skip the accessible-calls lookup when call_ids excludes calls"
date: 2026-11-20
area: "search"
crates:
  - "models_search"
  - "web"
paths:
  - "apps/web/src/features/crm/queries/company-search.test.ts"
  - "apps/web/src/features/crm/queries/company-search.ts"
  - "crates/models_search/src/unified.rs"
  - "crates/models_search/src/unified/test.rs"
severity: user-facing
source: enriched
---

# fix(search): skip the accessible-calls lookup when call_ids excludes calls

[#11558](https://github.com/macro-inc/macro/pull/11558), merged 2026-11-20.

## Symptom

Unified searches that excluded calls still spent time loading accessible call IDs.

## Root cause

`SearchEntityFilters::from` recognized the exclusion sentinel only in `channel_ids`, while the web baseline filters put it in `call_ids`.

## Fix

`models_search/src/unified.rs` excludes calls when either ID list contains the sentinel. Company search removes its duplicate filter workaround.

## How it was found

Production search spans showed the accessible calls lookup running on most unified searches.

## Prevention

`crates/models_search/src/unified/test.rs` checks the call-ID sentinel, and `apps/web/src/features/crm/queries/company-search.test.ts` checks the request.

## Prior art

None found.
