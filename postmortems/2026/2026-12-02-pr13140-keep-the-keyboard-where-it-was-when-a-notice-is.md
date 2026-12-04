---
pr: 13140
title: "fix(notices): keep the keyboard where it was when a notice is closed"
date: 2026-12-02
area: "notices"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/Toast/Toast.test.tsx"
  - "apps/web/src/lib/core/component/Toast/Toast.tsx"
severity: user-facing
source: enriched
---

# fix(notices): keep the keyboard where it was when a notice is closed

[#13140](https://github.com/macro-inc/macro/pull/13140), merged 2026-12-02.

## Symptom

Clicking a toast close control could leave list shortcuts inactive until the next click.

## Root cause

Mouse-down focused the toast button, which then disappeared on dismissal.

## Fix

Cancel mouse-down on both shared close controls in `apps/web/src/lib/core/component/Toast/Toast.tsx`. Click dismissal preserves prior focus and the controls remain tabbable.

## How it was found

_not recorded_

## Prevention

Cover dismissal focus in `apps/web/src/lib/core/component/Toast/Toast.test.tsx`.

## Prior art

None found.
