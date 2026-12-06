---
pr: 13739
title: "fix(discussion): keep a linked comment in view when it grows after landing"
date: 2026-12-04
area: "discussion"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/messages/scroll-to-rendered-target.test.ts"
  - "apps/web/src/lib/core/messages/scroll-to-rendered-target.ts"
  - "apps/web/src/lib/core/util/scrollAnchor.ts"
  - "postmortems/2026/2026-12-04-pr13739-keep-a-linked-comment-in-view-when-it-grows-after.md"
severity: user-facing
source: written
---

# fix(discussion): keep a linked comment in view when it grows after landing

[#13739](https://github.com/macro-inc/macro/pull/13739), merged YYYY-MM-DD.

## Symptom

On a phone, a comment notification for a project's newest comment opened the Discussion sheet at the comment, highlighted, but with its last line (24 px) under the sheet's composer.

## Root cause

The comment was the thread's last message, so the landing put its bottom exactly at the sheet's edge. A frame later, a task link inside it filled in its details (a comment marker and its assignee) on a third line (90 to 114 px). `holdLinkedElement` keeps the landed element's top where it landed for a second, so the added line ended below the scroll area.

## Fix

The hold's anchor for a linked element rises just enough to keep the element in view when it grows past the bottom of its view and still fits, by no more than it grew. Every other hold keeps the captured position.

## How it was found

The preview walk of #13723 sampled the comment's position frame by frame. It landed fully in view at 1982 ms, and one frame later it was 24 px taller with its top unchanged.

## Prevention

Unit tests that fail without the fix cover a held target that grows past its view's bottom. Guard tests pin every case that must not move: growth within the view, growth beyond the view's height, a shrinking target, a shrinking view, and a lift larger than the growth.

## Prior art

- [#13723](https://github.com/macro-inc/macro/pull/13723) postmortems/2026/2026-12-04-pr13723-land-a-phone-comment-link-once-its-sheet-has-opened.md: made the sheet land once it has opened; its preview walk found this.
