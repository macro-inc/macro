---
pr: 4940
title: "fix(debug-service): add skill frontmatter"
date: 2026-07-16
area: "debug-service"
crates: []
paths:
  - ".agents/skills/debug-service/SKILL.md"
severity: internal
source: backfilled
---

# fix(debug-service): add skill frontmatter

[#4940](https://github.com/macro-inc/macro/pull/4940), merged 2026-07-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- add required YAML frontmatter to the debug-service skill
- add a markdown heading while preserving the existing debugging instructions

## How it was found

_not recorded_

## Prevention

- ruby YAML parse confirmed the frontmatter includes name and description
- note: skill-creator quick_validate.py could not run because this environment is missing PyYAML

## Prior art

_not recorded_
