---
pr: 9251
title: "fix(mobile): open sheets without a focus ring on their first row"
date: 2026-11-02
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "apps/web/src/components/app/mobile/browser-test/drawer-focus.browser.e2e.ts"
  - "apps/web/src/components/app/mobile/browser-test/fixture.tsx"
  - "apps/web/src/features/block-agent/component/EffortSelector.test.tsx"
  - "apps/web/src/features/email-thread/views/mobile-email-compose.test.tsx"
severity: user-facing
source: backfilled
---

# fix(mobile): open sheets without a focus ring on their first row

[#9251](https://github.com/macro-inc/macro/pull/9251), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Mobile sheets opened with a blue focus ring drawn around their first row — the composer's `+` sheet ringed **Mention**, the tapped-user sheet ringed **Copy email**, and so on across the sheets built from `MobileDrawer.Item`.

Corvu's focus trap moves focus to the sheet's first tab stop when it opens. A browser paints the focus ring for a scripted focus that arrives while nothing on the page is focused, and a tapped button is not focused on iOS, so every sheet opened by tapping landed in exactly that state.

[Before: the composer add sheet with a blue focus ring around its first row](https://cursor.com/agents/bc-58fa007d-6a9e-4024-8907-419ba3eba10c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fbefore-focus-ring.png)
[After: the same sheet with no focus ring](https://cursor.com/agents/bc-58fa007d-6a9e-4024-8907-419ba3eba10c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fafter-no-focus-ring.png)

## Fix

The sheet takes focus itself when it opens, as a dialog does, instead of handing it to its first control. Corvu's content element already carries `tabindex="-1"`, so the focus trap, Escape, and the sheet's own announcement are unchanged.

```
open sheet
  │
  ├─ sheet names initialFocusEl / onInitialFocus ──► its own target  (unchanged)
  ├─ sheet already focused something inside ───────► leave it there  (unchanged)
  ├─ first tab stop is a text field ───────────────► that field      (unchanged)
  └─ otherwise ────────────────────────────────────► the sheet       (was: first row)
```

The text-field exception keeps a sheet opened to type in — a `Dialog` drawer wrapping a form, a repository search — opening with the caret in place.

The "already focused something inside" case matters because a sheet can move focus into itself while opening: the Settings sheet focuses the heading it announces when it drills into a section. Corvu's trap hid that collision rather than avoiding it — it captured the first tab stop at mount and focused it after paint, by which time navigation had detached that element, so the call was a silent no-op. Focusing the sheet lands on a connected element, so the steal became real and had to be handled. `SelectedEventDetails` already did this check by hand; it now belongs to every sheet.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/mobile/browser-test/drawer-focus.browser.e2e.ts`
- `apps/web/src/components/app/mobile/browser-test/fixture.tsx`
- `apps/web/src/features/block-agent/component/EffortSelector.test.tsx`
- `apps/web/src/features/email-thread/views/mobile-email-compose.test.tsx`

## Prior art

_not recorded_
