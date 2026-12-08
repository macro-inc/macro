---
pr: 13671
title: "fix(crm): build crm without its ports feature again"
date: 2026-12-04
area: "crm"
crates:
  - "crm"
paths:
  - "crates/crm/src/domain/model.rs"
  - "crates/crm/src/domain/stages.rs"
  - "crates/crm/src/outbound/companies_repo.rs"
  - "crates/crm/src/outbound/companies_repo/test/default_stages.rs"
  - "crates/crm/src/outbound/companies_repo/test/record_merge.rs"
  - "crates/crm/src/outbound/companies_repo/test/team_settings.rs"
  - "crates/crm/tests/pipeline_workflows.rs"
  - "crates/crm/tests/pipelines.rs"
  - "postmortems/2026/2026-12-04-pr13671-build-crm-without-its-ports-feature-again.md"
severity: internal
source: written
---

# fix(crm): build crm without its ports feature again

[#13671](https://github.com/macro-inc/macro/pull/13671), merged 2026-12-04.

## Symptom

Dev deploys failed from the merge of #13374: Deploy on Push stopped at
"Build search-processing-service binaries" with E0433 in
crates/crm/src/domain/model.rs, so no service or the web app deployed to dev.

## Root cause

#13374 added the team's default stages to `CrmTeamSettings` and its patch,
typed as `super::stages::TeamStage`. The stages module is compiled only with
crm's `ports` feature, and `model.rs` is compiled always. Crates that depend
on crm without `ports` (search_service with `search`, and through it
search_processing_service) could no longer compile crm. PR CI builds the
workspace with features unified, so it passed.

## Fix

`TeamStage`, a plain serializable record, moves into the model module next
to the settings that hold it, and its users import it from there.

## How it was found

Another coordinator saw the failed Deploy on Push run (47273564912) and
traced the compile error to #13374.

## Prevention

Before merging a crm change that adds a type to an always-compiled module,
build crm with `--no-default-features` and with each consumer's feature set,
and build the services that use it without `ports` (search_processing_service).

## Prior art

- [#8696](https://github.com/macro-inc/macro/pull/8696): a cfg gate in a shared crate also passed PR CI and broke deploy builds.
