---
pr: 9575
title: "fix(web): paste clipboard screenshots and space name tooltips in Safari"
date: 2026-11-04
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/EventGuestsEditor.tsx"
  - "apps/web/src/features/command/CommandItem.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
  - "apps/web/src/lib/core/component/ForwardMessageComposer/browser-test/images.browser.e2e.ts"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
  - "apps/web/src/lib/core/util/dataTransfer.ts"
  - "apps/web/src/lib/core/util/tests/data-transfer.test.ts"
severity: user-facing
source: backfilled
---

# fix(web): paste clipboard screenshots and space name tooltips in Safari

[#9575](https://github.com/macro-inc/macro/pull/9575), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Two Safari-only bugs:

- Pasting a screenshot that was copied straight to the clipboard did
  nothing. For an in-memory clipboard image, WebKit's
  `webkitGetAsEntry()` returns a file entry whose `file()` fails with
  `NotFoundError`, because the image has no path on disk. The paste
  handler had already cancelled the default paste, so the image was
  dropped silently. Chrome returns no entry for clipboard images, so it
  fell through to `getAsFile()` and worked. Files copied from the file
  system have real paths and worked in both.
- Safari shows the full text of a truncated element as a tooltip when it
  has no `title`. Person rows separated the name and email with a CSS
  margin, which isn't text, so the tooltip ran the name and email
  together. Chrome has no such tooltip.

## Fix

- `core/util/dataTransfer.ts`: `itemToEntry` uses `webkitGetAsEntry()`
  only to recognise folders and reads files with `getAsFile()`, keeping
  the entry as the fallback when there is no file. Drag-and-drop shares
  this path; nothing downstream needs the entry's on-disk path. A unit
  test covers an entry whose `file()` fails.
- The Share composer's drop test hides `getAsFile()` so it still
  exercises its held entry (a slow filesystem read).
- Person rows separate the name and email with an en space (U+2002)
  instead of `ml-[0.5em]`, keeping the same gap. Two plain spaces would
  collapse to one under `white-space: nowrap`. This covers the property
  people picker (task assignees), Command K contact and user rows, the
  recipient selector, and the event guest editor. The mentions menu sets
  its own `title`, so it was not affected.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/ForwardMessageComposer/browser-test/images.browser.e2e.ts`
- `apps/web/src/lib/core/util/tests/data-transfer.test.ts`

## Prior art

_not recorded_
