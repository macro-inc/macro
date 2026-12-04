---
pr: 6273
title: "fix(crm): map seeded stages back to their default stage id"
date: 2026-09-09
area: "crm"
crates:
  - "crm"
  - "macro_db_client"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-40f4b298b8e963ca4c654ace4753c9bc1a684bd541ab59ac0e87e74c677b0d99.json"
  - ".sqlx/query-961a8382bf6ff935ca54252592e1469d5ed9260f7bcaed4ae526e35d7ae7cde0.json"
  - ".sqlx/query-ff405bc5e288a4914436b6811c883416459ce49e240e2eba19505303f06bec54.json"
  - "apps/web/src/features/companies/crm/deal-stages.ts"
  - "apps/web/src/features/companies/crm/team-crm-config.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/crmTeamSettingsResponse.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/crmTeamSettingsResponseLegacyStageIds.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/crm/src/domain/model.rs"
  - "crates/crm/src/domain/stages.rs"
  - "crates/crm/src/domain/stages/test.rs"
  - "crates/crm/src/inbound/axum_router/team_settings.rs"
  - "crates/crm/src/outbound/companies_repo.rs"
  - "crates/crm/src/outbound/companies_repo/test/team_settings.rs"
  - "crates/macro_db_client/migrations/20260908210000_crm_legacy_stage_ids.down.sql"
  - "crates/macro_db_client/migrations/20260908210000_crm_legacy_stage_ids.up.sql"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: backfilled
---

# fix(crm): map seeded stages back to their default stage id

[#6273](https://github.com/macro-inc/macro/pull/6273), merged 2026-09-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Renaming a seeded stage dropped every company not moved since Customize into No stage: they still hold the system Stage value, matched by label.

Team settings now record which default each seeded stage came from. The frontend resolves through that map before falling back to labels. Deleting a seeded stage drops its entry; reset clears the map.

Found testing #6244 on dev. Goes with #6270.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
