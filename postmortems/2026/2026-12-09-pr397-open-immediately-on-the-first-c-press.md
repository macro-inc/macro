---
pr: 397
title: "fix(create-menu): open immediately on the first c press"
date: 2026-12-09
area: "create-menu"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/command/CarouselLauncher.tsx"
  - "apps/web/src/features/command/DetailsLauncher.tsx"
  - "apps/web/src/features/command/Launcher.test.tsx"
  - "apps/web/src/features/command/Launcher.tsx"
  - "apps/web/src/features/command/launcher-types.ts"
  - "apps/web/tests/functional/settings-navigation.spec.ts"
  - "apps/web/tests/functional/settings-navigation/fixture.tsx"
  - "apps/web/tests/functional/settings-navigation/launcher-fixture.tsx"
  - "docs/agent-guide/navigation.md"
  - "postmortems/2026/2026-12-09-pr397-open-immediately-on-the-first-c-press.md"
severity: user-facing
source: written
---

# fix(create-menu): open immediately on the first c press

[#397](https://github.com/macro-inc/macro-internal/pull/397).

## Symptom

The first press of `C` could place a loading pane beside the open create
menu. The extra pane displaced the menu and delayed search readiness.

## Root cause

The launcher loaded each desktop layout through a Solid lazy resource.
When the carousel flag resolved after Details had opened, the dialog kept
the Details pane mounted while the Carousel import was pending. Suspense
inserted the full-width fallback beside Details in the same flex row.
A live layout switch during the flag transition also briefly mounted both
layouts with static imports.

## Fix

Statically import both desktop layouts into the existing launcher and
remove its visible loading boundary. Read the layout flag once when the
dialog content mounts so a refresh applies on the next open. Both layouts
use the same launcher shell for commands, focus, and keyboard handling.

## How it was found

A first-open screenshot showed both panes. Chromium reproduced the same
layout by resolving the flag after Details opened and holding the Carousel
chunk request.

## Prevention

The Chromium regression presses `C` on a fresh page with the old layout
requests held. It checks that one usable menu appears immediately, search
keeps its focus and query through flag delivery, and the updated layout
appears on the next open.

## Prior art

- [Keep pre-mount create menu keystrokes in search](https://github.com/macro-inc/macro/pull/13832).
- [Unify skeletons across the web app](https://github.com/macro-inc/macro/pull/14127).
