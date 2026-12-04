---
pr: 13271
title: "fix(teammate-sidebar): full-height panel on first paint, readable mail address"
date: 2026-12-03
area: "teammate-sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-creator/agent-creator-view.tsx"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/channels-view/components/AgentDraftDetail.tsx"
  - "apps/web/src/features/channels-view/components/agent-draft-chat-host.tsx"
  - "apps/web/src/features/teammate-sidebar/AGENTS.md"
  - "apps/web/src/features/teammate-sidebar/browser-test/sidebar.browser.e2e.ts"
  - "apps/web/src/features/teammate-sidebar/browser-test/sidebar.tsx"
  - "apps/web/src/features/teammate-sidebar/views/panes/mail-pane.tsx"
  - "apps/web/src/features/teammate-sidebar/views/panes/pane-states.tsx"
  - "apps/web/src/features/teammate-sidebar/views/shared/teammate-sidebar-body.tsx"
  - "apps/web/src/features/teammate-sidebar/views/teammate-sidebar.tsx"
  - "apps/web/src/lib/i18n/locales/en/teammate-sidebar.ts"
severity: user-facing
source: backfilled
---

# fix(teammate-sidebar): full-height panel on first paint, readable mail address

[#13271](https://github.com/macro-inc/macro/pull/13271), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The teammate side panel had four rough edges in the DM:
- In the agent creator's draft DM, the panel's divider started below the header.
- In every teammate DM, the panel appeared about half a second after the conversation, because its code loaded lazily.
- The Mail pane cut the address short, and its empty state repeated the address in a wrapped sentence.
- Empty states sat centred in the pane's remaining height.

## Fix

- **Full-height divider:** the agent creator's hosts put `TeammateSidebarFrame` around both the header and the body, as a DM does. The divider now runs to the top of the view.
- **No pop-in:** the frame, panel and head are imported statically, so they render in the same pass as the conversation. Only each pane's code loads lazily, behind its existing loading rows.
- **Mail address:** the label "Address" now sits above the full address. The address breaks before the `@` first, and inside a part only when that part alone is too wide. The copy button sits beside it.
- **Mail empty state:** "No mail yet" / "Mail sent to this address shows here." It no longer repeats the address.
- **Empty and error states:** `PaneMessage` and `PaneError` share one `PaneState`. It fills the pane and sits a fixed distance below its top in every pane.
- **Browser fixture:** new `?draft`, `?sidebar=<px>` and `?mail=empty` modes. New tests cover:
  - the sidebar painting with the conversation;
  - the draft DM divider reaching the top;
  - the whole address showing at 300px and 520px;
  - no repeated address in the mail empty state;
  - the empty-state position.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/teammate-sidebar/browser-test/sidebar.browser.e2e.ts`
- `apps/web/src/features/teammate-sidebar/browser-test/sidebar.tsx`

## Prior art

_not recorded_
