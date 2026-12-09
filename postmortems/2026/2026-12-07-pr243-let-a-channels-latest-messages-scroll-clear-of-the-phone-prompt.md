---
pr: 243
title: "fix(channels): let a channel's latest messages scroll clear of the phone prompt"
date: 2026-12-07
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/docs/mobile-ui-patterns.md"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/ScrollToBottomOverlay.tsx"
  - "apps/web/tests/channels-e2e/harness/api.ts"
  - "apps/web/tests/channels-e2e/ledger/inventory.tsv"
  - "apps/web/tests/channels-e2e/scroll.spec.ts"
  - "docs/agent-guide/channels.md"
  - "postmortems/2026/2026-12-07-pr243-let-a-channels-latest-messages-scroll-clear-of-the-phone-prompt.md"
severity: user-facing
source: written
---

# fix(channels): let a channel's latest messages scroll clear of the phone prompt

[#243](https://github.com/macro-inc/macro-internal/pull/243).

## Symptom

On a phone, while a persistent prompt such as Update your time zone? showed, it covered the bottom of a channel. At the end of the list the latest message sat 153px under the prompt's top, and a tap on it, or on the Jump to latest button, hit the prompt.

## Root cause

The channel's thread list ended its scroll range at the composer and dock (`FloatRegions.hostHeight() - 4`), and Jump to latest sat 12px above the dock. Phone prompts sit in their own stack above the dock, so neither the list nor the button left room for them. #13773 added `mobilePromptReach()` for this, but only the Calendar settings pages read it.

## Fix

On touch, the list's end inset is the dock plus the prompt's reach plus 16px while a prompt shows, so the list ends 1rem above the prompt. A call's panel is excluded, because its sheet covers the prompt. Jump to latest takes the same end inset and sits 16px above it, level with the unread pill. `ThreadList` already follows the latest message when the end inset changes at the bottom, so the latest message moves above the prompt when it appears and back down once it is answered.

## How it was found

A dev walk at phone width, while checking another channel fix: a tap on the last message's event chip hit the prompt.

## Prevention

SCROLL-05 in the channels end-to-end suite (`apps/web/tests/channels-e2e/scroll.spec.ts`) opens a channel on a phone whose device is in another time zone than the person's, so the real Update your time zone? prompt shows, and checks:

- the latest message ends above the prompt and its bottom edge takes a press;
- Jump to latest sits above the prompt and works;
- after Not now, the latest message moves back down.

Against the old code the latest message ends 152.5px under the prompt. With only the list fixed, Jump to latest ends under it. Those numbers come from the PR's first version of the test, in the call-thread browser suite, which main has since removed. `apps/web/docs/mobile-ui-patterns.md` names the channel as a reader of the reach and covers buttons that float over a list's end.

## Prior art

- [#13773](https://github.com/macro-inc/macro/pull/13773): added `mobilePromptReach` for the phone Calendar settings pages. Other pages had to opt in, and the channel hadn't.
- [#13359](https://github.com/macro-inc/macro/pull/13359): reserves room at the list's end while the unread pill points down. That reserve adds on top of the new end inset, and the pill reads the same inset.
- [#9265](https://github.com/macro-inc/macro/pull/9265): split the phone prompt and transient stacks and lifted prompts over the transient notice. The reach includes that lift.
- [#8959](https://github.com/macro-inc/macro/pull/8959) and [#12181](https://github.com/macro-inc/macro/pull/12181): placed Jump to latest on a plain wrapper over the dock island, with the gutter only. The new offset goes on that wrapper too.
- [#8718](https://github.com/macro-inc/macro/pull/8718) and [#8707](https://github.com/macro-inc/macro/pull/8707): used to hide prompts over marked views. #8840 removed the rule behind that, so pages now need room for the prompt instead.
