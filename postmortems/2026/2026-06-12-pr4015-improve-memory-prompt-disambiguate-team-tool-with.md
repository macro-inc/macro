---
pr: 4015
title: "fix(ai): improve memory prompt + disambiguate team tool with job title"
date: 2026-06-12
area: "ai"
crates: []
paths:
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "rust/cloud-storage/memory/src/domain/service.rs"
  - "rust/cloud-storage/teams/src/inbound/toolset/list_team_members.rs"
severity: user-facing
source: enriched
---

# fix(ai): improve memory prompt + disambiguate team tool with job title

[#4015](https://github.com/macro-inc/macro/pull/4015), merged 2026-06-12.

## Symptom

Generated memory could contain process narration or infer someone's corporate title from their team permissions.

## Root cause

The memory generator accepted free-form output, and `list_team_members` returned roles without distinguishing workspace permissions from job titles.

## Fix

Require tagged memory output in `memory/src/domain/service.rs`, extract only the tagged content, and reject missing tags. Require explicit evidence for corporate titles and clarify the permission roles in `teams/src/inbound/toolset/list_team_members.rs`.

## How it was found

_not recorded_

## Prevention

`extract_memory_body` and the generation handler require a delimited memory body.

## Prior art

None found.
