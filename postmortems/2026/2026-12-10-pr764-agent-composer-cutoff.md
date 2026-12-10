---
pr: 764
title: "fix(agents): keep session banners inside ChangesSplit so composer is not clipped"
date: 2026-12-10
area: "agents"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/block-agent/AGENTS.md"
  - "apps/web/src/features/block-agent/component/AgentBlockLayout.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentBlockLayout.tsx"
  - "apps/web/src/features/block-agent/component/Block.tsx"
  - "apps/web/tests/ui/agent-composer/composer-layout.browser.e2e.ts"
  - "apps/web/tests/ui/agent-composer/fixture.tsx"
  - "apps/web/tests/ui/agent-composer/index.html"
  - "apps/web/tests/ui/agent-composer/playwright.config.ts"
  - "apps/web/tests/ui/agent-composer/vite.config.ts"
severity: user-facing
source: written
---

# fix(agents): keep session banners inside ChangesSplit so composer is not clipped

[#764](https://github.com/macro-inc/macro-internal/pull/764).

## Symptom

When a session-level banner (`ConnectorsOutageBanner` or `AgentPreviewBanner`) was visible in an agent session block (such as the Home preview pane at `/app/home/agent/:id` or a standalone agent split), the bottom half of `AgentComposer` — including the entire action row (`+`, model selector, mic, and send button) — was pushed past the bottom edge of the pane and clipped.

## Root cause

`apps/web/src/features/block-agent/component/Block.tsx` rendered `<AgentPreviewBanner />` and `<ConnectorsOutageBanner />` directly inside `<SidePanel.Layout>` before `<ChangesSplit>`. `<SidePanel.Layout>` places its children directly inside a block-formatted `<Resize.Panel id="side-panel-main">` (`height: 100%`), while `<ChangesSplit>` renders a `size-full` (`height: 100%`) container. Any banner placed as a sibling before `<ChangesSplit>` therefore pushed the 100%-tall `<ChangesSplit>` down by the banner's height (52–62px for an outage/reconnect banner, ~37px for the preview banner), and the outer `overflow-hidden` container clipped the bottom of the composer.

## Fix

Extracted `AgentBlockLayout` (`apps/web/src/features/block-agent/component/AgentBlockLayout.tsx`) and moved the `banners` slot inside `<ChangesSplit>`'s flex column (`[data-changes-content]`) above the `flex-1 min-h-0` transcript and `shrink-0` composer. Updated `Block.tsx` to pass `<AgentPreviewBanner />` and `<ConnectorsOutageBanner />` via `AgentBlockLayout`'s `banners` slot so banners take space from the scrollable transcript rather than pushing `<ChangesSplit>` past the pane bottom.

## How it was found

Reported from screenshots of the live dev web app showing the bottom half of the agent composer clipped while the connectors outage banner was visible at the top of the session pane. Confirmed and reproduced pixel-for-pixel in headless Chromium before applying the fix.

## Prevention

- Added `apps/web/src/features/block-agent/component/AgentBlockLayout.test.tsx` asserting that banners mount inside `[data-changes-content]` above the transcript and composer with no sibling elements preceding `[data-changes-host]` inside `SidePanel.Layout`.
- Added a 9-scenario Playwright Chromium regression suite (`apps/web/tests/ui/agent-composer/composer-layout.browser.e2e.ts`) verifying that the full composer and Send button remain inside the pane with positive bottom margin across dark/light themes, Home preview and standalone split hosts, outage/reconnect/preview/stacked banners, short viewports (`1280x600`), and banner dismissal.
- Documented the layout invariant in `apps/web/src/features/block-agent/AGENTS.md`.

## Prior art

- `postmortems/2026/2026-12-06-pr14417-keep-the-composer-in-place-when-the-outage-notice.md` — outage notice rendered as a sibling above the composer grid shifted the composer on Home and the Agents new conversation page.
- `postmortems/2026/2026-09-26-pr7045-match-agent-composer-bottom-margins-to-the.md` — aligned `Block.tsx` desktop agent composer bottom padding (10px) with the channel composer.
