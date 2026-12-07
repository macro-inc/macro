---
pr: 1142
title: "fix(sharing): hide access level select for email sharing"
date: 2026-02-11
area: "sharing"
crates: []
paths:
  - "js/app/packages/core/component/ForwardToChannel.tsx"
  - "js/app/packages/core/component/TopBar/ShareButton.tsx"
severity: user-facing
source: enriched
---

# fix(sharing): hide access level select for email sharing

[#1142](https://github.com/macro-inc/macro/pull/1142), merged 2026-02-11.

## Symptom

The email share dialog showed an access-level selector whose other levels did not apply to email.

## Root cause

`ForwardToChannel.tsx` used the owner-based selector condition regardless of the entity type being forwarded.

## Fix

`ShareButton.tsx` hides the selector for email and passes `view` as the initial level. `ForwardToChannel.tsx` accepts both options while retaining its defaults for other callers.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
