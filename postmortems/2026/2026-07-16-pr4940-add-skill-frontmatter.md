---
pr: 4940
title: "fix(debug-service): add skill frontmatter"
date: 2026-07-16
area: "debug-service"
crates: []
paths:
  - ".agents/skills/debug-service/SKILL.md"
severity: internal
source: enriched
---

# fix(debug-service): add skill frontmatter

[#4940](https://github.com/macro-inc/macro/pull/4940), merged 2026-07-16.

## Symptom

_not recorded_

## Root cause

The debug-service skill lacked the required YAML name and description.

## Fix

Add the metadata and a Markdown heading to `.agents/skills/debug-service/SKILL.md`. The frontmatter now declares the skill's name and purpose.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
