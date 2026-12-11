---
pr: 1082
title: "fix(agents): keep the tablet agent header in its reserved space"
date: 2026-12-11
area: "agents"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/agents-view/components/AgentSessionFrame.tsx"
  - "apps/web/src/features/agents-view/components/AgentSessionPane.tsx"
  - "apps/web/tests/ui/agent-composer/composer-layout.browser.e2e.ts"
  - "apps/web/tests/ui/agent-composer/fixture.tsx"
  - "rules/ast-grep/tsx-no-device-composition.yml"
  - "postmortems/2026/2026-12-11-pr1082-keep-the-tablet-agent-header-in-its-reserved-space.md"
severity: user-facing
source: written
---

# fix(agents): keep the tablet agent header in its reserved space

[#1082](https://github.com/macro-inc/macro-internal/pull/1082).

## Symptom

On a touch tablet, an agent conversation in the Agents view showed an empty
band at the top, and its header sat one header height lower than its space.
There it covered the connections notice, the pinned prompt and the first lines
of the transcript.

## Root cause

On touch, a pane's top bar floats (`absolute top-0`) and `ViewShell.Main`
reserves its height as `--mobile-content-inset-top`. The Agents view's `<main>`
pads its content by that inset. The session header was rendered inside
`ChangesSplit`, whose touch wrapper is `relative` and starts below that padding,
so the header floated against the wrapper rather than the frame. It was drawn
from the inset plus 8px down, over the content the padding was meant to clear.
When the header moved into the session pane, nothing checked its position on a
tablet: the phone opens a conversation in the agent block, whose header sits
outside the split.

## Fix

`AgentSessionFrame` renders the touch header scope and the header above
`ChangesSplit`, as the phone agent block does, so the header floats at the
frame's top and the padding sits under it. `AgentSessionPane` uses the frame.
Desktop is unchanged. With the Changes pane open on a tablet, the header now
stays above the pane, as on a phone.

## How it was found

Seen on a tablet while checking the phone fix for the connections notice
(#1031). On a dev build the header spanned 92–176 px over the notice at
104–166 px, while the frame reserved 0–92 px.

## Prevention

The agent-composer fixture renders the real `AgentSessionFrame` inside an
Agents-view host. A tablet test checks that the header starts at the frame's
top and that the content and the notice start below it, with and without the
notice. It fails when the header moves back inside `ChangesSplit`.

## Prior art

- #9847 (0da39357382) put the session's touch header in `AgentSessionPane`,
  inside `ChangesSplit`, which is where this regression came from.
- #8766 (b62b3f790ad) added the Agents view's padding by the touch inset.
- #7488 (41b66e23079) put `ChangesSplit` in the session pane with its
  `relative` touch wrapper.
- [2026-10-24 pr8775](2026-10-24-pr8775-keep-the-phone-pr-top-bar-below-the-status-bar.md):
  a touch top bar drawn somewhere other than the space its view reserved for it.
- #1031: the phone connections notice under the header.
