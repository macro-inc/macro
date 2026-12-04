---
pr: 7100
title: "fix(agents): stop images in the last agent reply flashing on send"
date: 2026-09-28
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/parts/TextPart.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/TextPart.tsx"
severity: user-facing
source: backfilled
---

# fix(agents): stop images in the last agent reply flashing on send

[#7100](https://github.com/macro-inc/macro/pull/7100), merged 2026-09-28.

## Symptom

Sending a message in an agent session makes the images in the previous agent reply flash: each one drops back to its "Loading image" placeholder and reloads.

When a prompt is sent, the session starts working before the new user message is in the list. For a moment the previous, finished agent message counts as the live turn, so its `TextPart` gets `inFlight=true`, and flips back once the prompt lands. `TextPart`'s markdown accessor reads `inFlight`, so each flip re-ran `StaticMarkdown`'s effects even though the string was unchanged. `StaticMarkdown` re-parses and rebuilds the whole message DOM, twice (sync parse plus the `replaceCitations` parse), which creates a new `` for every image.

## Root cause

_not recorded_

## Fix

Memoize the markdown string in `TextPart`, so an `inFlight` flip that leaves the text unchanged doesn't reach `StaticMarkdown`.

## How it was found

_not recorded_

## Prevention

- Reproduced on a local stack (`run_local --with-chrome`) with a `MutationObserver` on the transcript's images. The agent replied with two markdown images, then I sent "Say ok.":
  - before: both images recreated 6 times (3 pairs)
  - after: 0 recreations
- Attachment images (`AttachmentPart`) were not affected in any scenario I tried: multiple attachments, a queued send during streaming, mobile viewport, Fast 3G.
- `TextPart.test.tsx`: fails without the fix, passes with it.
- `just check` passes.

## Prior art

_not recorded_
