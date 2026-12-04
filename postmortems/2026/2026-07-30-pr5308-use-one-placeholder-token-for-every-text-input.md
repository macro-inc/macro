---
pr: 5308
title: "fix(web): use one placeholder token for every text input"
date: 2026-07-30
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-automation/component/automationUtils.ts"
  - "apps/web/src/features/block-code/component/CodeFileTypeChip.tsx"
  - "apps/web/src/features/block-pdf/component/PageNumberInput.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/mobile-filter-drawer.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchable-multi-select.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/companies/CompanyViewsMenu.tsx"
  - "apps/web/src/features/onboarding/MobileWebWelcome.tsx"
  - "apps/web/src/features/property/tags/TagEditorDialog.tsx"
  - "apps/web/src/features/settings/Account.tsx"
  - "apps/web/src/features/settings/Appearance.tsx"
  - "apps/web/src/features/settings/Crm.tsx"
  - "apps/web/src/features/settings/Team.tsx"
  - "apps/web/src/features/team-invitations/invite-modal.tsx"
  - "apps/web/src/features/theme/components/ThemeEditor.tsx"
  - "apps/web/src/index.css"
  - "apps/web/src/lib/core/component/FindBar.tsx"
severity: user-facing
source: backfilled
---

# fix(web): use one placeholder token for every text input

[#5308](https://github.com/macro-inc/macro/pull/5308), merged 2026-07-30.

## Symptom

_not recorded_

## Root cause

Placeholders read at three different weights depending on which screen you were on, and settings sat two ramp steps more prominent than the composer right next to it. The `text-ink/30` variant was worse than merely inconsistent: a fixed 30% alpha of ink doesn't adapt per theme the way the ramp tokens do.

## Fix

Every placeholder in the web app now resolves to `ink-placeholder` — 44 usages, no holdouts. It was styled four different ways before:

| Was | Where |
|---|---|
| `text-ink-placeholder` (c4) | chat/channel composers, most channel inputs — **the convention this PR standardizes on** |
| `text-ink-extra-muted` (c2) | settings panels, PDF page number, code file-type chip |
| `text-ink-muted` (c1) | find bar, mobile filter drawer |
| `text-ink/30` (fixed alpha) | CRM/team confirm dialogs, tag editor, invite modal, mobile welcome, automation inputs |
| `text-ink-faint` (**undefined**) | next-soup filter bars, company views menu |

The ink ramp already has a purpose-named step for this — `--color-ink-placeholder: var(--c4)`, the faintest — so `settings-input` in `index.css` and 15 call sites now point at it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
