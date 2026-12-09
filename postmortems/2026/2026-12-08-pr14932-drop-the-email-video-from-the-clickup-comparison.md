---
pr: 14932
title: "fix(marketing): drop the email video from the ClickUp comparison"
date: 2026-12-08
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/routes/posts/entries/macro-vs-clickup/index.tsx"
  - "postmortems/2026/2026-12-08-pr14932-drop-the-email-video-from-the-clickup-comparison.md"
severity: user-facing
source: written
---

# fix(marketing): drop the email video from the ClickUp comparison

[#14932](https://github.com/macro-inc/macro/pull/14932).

## Symptom

The ClickUp comparison opened on a YouTube embed of the Macro Mail product demo. The clip and its caption are about email, and the page has no ClickUp video.

## Root cause

`postMeta.heroVideo` on the ClickUp post reused YouTube id `tnsxkywzTvY`, the Macro Mail demo. The Superhuman comparison uses that same id as its hero. Slack, Notion, and Linear each have their own ids. The ClickUp post copied the email clip into the shared comparison-post hero slot.

## Fix

Removed `heroVideo` and its id constant from the ClickUp post only. The post page already falls back to the ClickUp cover when that field is absent. Inline product graphics stay; they match the sections around them and are not videos.

## How it was found

A reader reported an email-product video on the ClickUp comparison.

## Prevention

None. The same YouTube id is the correct hero on the Superhuman comparison and on the email product pages. A check that banned it would reject those. This was one post's editorial metadata.

## Prior art

None found.
