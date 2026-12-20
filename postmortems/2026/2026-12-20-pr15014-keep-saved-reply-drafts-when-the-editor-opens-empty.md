---
pr: 15014
title: "fix(email): keep saved reply drafts when the editor opens empty"
date: 2026-12-20
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
severity: user-facing
source: written
---

# fix(email): keep saved reply drafts when the editor opens empty

## Symptom

Closing or leaving an untouched image-only reply could delete the saved draft.

## Root cause

The editor skips ordinary `<img>` elements without its image attributes. Both
close paths treated an empty editor as proof that the reply had no saved draft.

## Fix

Both paths keep untouched drafts with an ID. A new empty reply or a reply
cleared during editing still follows the normal discard path.

## How it was found

Tracing a reply imported from a mail provider showed that `collectDraft()`
returned null even though the reply still had a draft ID.

## Prevention

Controller tests leave an image-only draft on mobile and desktop and check
that neither path writes or deletes it. They also check that clearing a reply
after its first local save discards it immediately, before autosave runs.

## Prior art

- [#14732](https://github.com/macro-inc/macro/pull/14732) preserved the reply's saved identity across a cache miss.
- [#8804](https://github.com/macro-inc/macro/pull/8804) serialized saves and deletes to prevent overlapping writes.
- [#566](https://github.com/macro-inc/macro/pull/566) handled deletion after clearing content. An empty initial editor can also result from import.
