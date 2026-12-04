---
pr: 8583
title: "fix(projects): keep inherited access when an edit does not move a folder"
date: 2026-10-23
area: "projects"
crates:
  - "projects"
paths:
  - "crates/projects/src/domain/service.rs"
  - "crates/projects/src/domain/service/tests.rs"
severity: user-facing
source: enriched
---

# fix(projects): keep inherited access when an edit does not move a folder

[#8583](https://github.com/macro-inc/macro/pull/8583), merged 2026-10-23.

## Symptom

Renaming or sharing a nested folder could remove access inherited from its parent.

## Root cause

 `edit_project` called the entity access `move_project` handler on all edits, even when
the request did not set a parent.

## Fix

`crates/projects/src/domain/service.rs` checks for a requested parent before calling the
access move. Edits that keep the parent preserve its inherited access.

## How it was found

_not recorded_

## Prevention

`crates/projects/src/domain/service/tests.rs` expects no entity-access move when sharing
a nested project.

## Prior art

None found.
