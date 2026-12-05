---
pr: 13565
title: "fix(agents): align presented cards with the reply text"
date: 2026-12-03
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/parts/DisplayResultsToolCall.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/BotCredential.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/Cards.tsx"
  - "apps/web/src/features/block-agent/browser-test/cards.browser.e2e.ts"
  - "apps/web/src/features/block-agent/browser-test/cards.html"
  - "apps/web/src/features/block-agent/browser-test/cards.tsx"
  - "apps/web/src/features/block-agent/browser-test/README.md"
severity: user-facing
source: written
---

# fix(agents): align presented cards with the reply text

[#13565](https://github.com/macro-inc/macro/pull/13565).

## Symptom

A card an agent presented in a session (here, the document it had just
created) sat 108px right of the reply text above and below it, as if
floating in the middle of the transcript.

## Root cause

`DisplayResultsToolCall` wrapped every presented view in a container that gave
agent cards and the narrow view blocks (`data-view-card`) `mx-auto`. In a
transcript wider than the card's `max-w-2xl`, that centered the card while
the reply text stays left-aligned, so the card lined up with nothing.

## Fix

Removed the centering wrapper and the `data-view-card` markers only it read.
Presented cards start at the transcript's left edge again, in line with the
reply text.

## How it was found

From the report's screenshot and the session's folded log: the card was a
`PresentView` `cards` widget, rendered by `DisplayResultsToolCall`, whose
wrapper was added deliberately by #12588.

## Prevention

`block-agent/browser-test/cards.browser.e2e.ts` renders a reply with a
presented card between two paragraphs and checks, on desktop and phone, that
the card's left edge matches the reply text's. Only desktop catches a
regression (108px off before this fix): on a phone the transcript is narrower
than the card's `max-w-2xl`, so centering changes nothing there.

## Prior art

- [#12588](https://github.com/macro-inc/macro/pull/12588) centered narrow
  result cards to fill the empty band to their right. This reverses it: in a
  transcript, alignment with the surrounding text matters more than balance,
  and centering left the card on no edge of anything near it.
