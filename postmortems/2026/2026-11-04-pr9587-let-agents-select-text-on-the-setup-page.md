---
pr: 9587
title: "fix(web): let agents select text on the setup page"
date: 2026-11-04
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-setup/agent-setup-page.tsx"
severity: user-facing
source: enriched
---

# fix(web): let agents select text on the setup page

[#9587](https://github.com/macro-inc/macro/pull/9587), merged 2026-11-04.

## Symptom

Text on the agent setup page could not be selected for copying.

## Root cause

`agent-setup-page.tsx` used containers that did not opt back into text selection from the application default.

## Fix

The page renders markdown blocks in selectable paragraphs and removes the previous `main` and `pre` wrappers. Setup text can be selected directly.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
