---
pr: 1031
title: "fix(agents): keep the connections notice below the phone header"
date: 2026-12-11
area: "agents"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/block-agent/AGENTS.md"
  - "apps/web/src/features/block-agent/component/AgentBlockLayout.tsx"
  - "apps/web/src/features/settings/connections/outage-banner.tsx"
  - "apps/web/tests/ui/agent-composer/composer-layout.browser.e2e.ts"
  - "apps/web/tests/ui/agent-composer/fixture.tsx"
  - "postmortems/2026/2026-12-11-pr1031-keep-the-connections-notice-below-the-phone-header.md"
severity: user-facing
source: written
---

# fix(agents): keep the connections notice below the phone header

[#1031](https://github.com/macro-inc/macro-internal/pull/1031).

## Symptom

On a phone, an agent session's connections outage notice sat at the top of the session under the status bar and the floating header, unreadable, with its close button partly under the header's buttons. The transcript's first rows and the pinned prompt sat about a third of the way down the screen.

## Root cause

#764 moved session banners into `AgentBlockLayout`'s `banners` slot inside `ChangesSplit`'s flex column. That fixed the clipped composer, but on touch the split header floats over that column, so the slot's first banner rendered under it. The transcript below the banner still added the split's `contentOffsetTop` to its top inset and pinned-prompt position, assuming it started under the header, so it cleared the header a second time.

## Fix

On touch, while a banner is showing, the slot pads itself by `contentOffsetTop` and gives the transcript a `SplitPanelContext` whose `contentOffsetTop` is zero, as `ChannelDetailLayout` does for content under its header. The outage notice's close button gets a 44pt touch target through a `touch:before:` inset. Its dismissal already persisted by notice id.

## How it was found

A phone screenshot from an internal user, reproduced on dev at 390×844 with iPhone insets and a forced outage notice.

## Prevention

The agent-composer browser suite has a phone scenario (390×844, touch) with a header offset. It fails if the notice starts above the offset, if the transcript under it adds the header again, or if any corner of a 44pt target around the close button misses it.

## Prior art

- `postmortems/2026/2026-12-10-pr764-agent-composer-cutoff.md`: created the banners slot whose placement put the notice under the floating header. Any padding must keep banners inside `[data-changes-content]`.
- `postmortems/2026/2026-12-10-pr627-keep-the-email-opt-in-banner-below-the-phone-status-bar.md`: a banner above touch content pads itself for the floating chrome, and the content after it zeroes that inset so it isn't counted twice.
- `postmortems/2026/2026-12-10-pr736-keep-the-phone-crm-settings-header-below-the-status-bar.md`: check which inset each layer actually reads before zeroing one.
- `postmortems/2026/2026-12-04-pr13766-start-a-pdfs-toolbar-below-the-touch-header.md`: a row above full-frame content pads by the inset and zeroes it for the content below.
- `postmortems/2026/2026-12-06-pr14417-keep-the-composer-in-place-when-the-outage-notice.md`: an earlier case of the outage notice moving the composer when rendered as a sibling above it.
