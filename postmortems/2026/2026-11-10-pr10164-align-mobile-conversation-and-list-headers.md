---
pr: 10164
title: "fix(whatsapp): align mobile conversation and list headers"
date: 2026-11-10
area: "whatsapp"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/tests/SplitPanel-frame-close.test.tsx"
  - "apps/web/src/components/app/split-layout/tests/SplitPanel-header-targets.test.tsx"
  - "apps/web/src/features/external-chat/AGENTS.md"
  - "apps/web/src/features/external-chat/components/chat-header.tsx"
  - "apps/web/src/features/external-chat/external-chat-entry.tsx"
  - "apps/web/src/features/external-chat/views/external-chat-view.tsx"
  - "apps/web/src/features/external-view/external-view-skeleton.tsx"
  - "apps/web/src/features/external-view/external-view.tsx"
  - "apps/web/src/features/external-view/route-views.tsx"
  - "apps/web/tests/functional/whatsapp-linked/fixture.tsx"
  - "apps/web/tests/functional/whatsapp-linked/split-header-fixture.tsx"
  - "docs/agent-guide/external.md"
severity: user-facing
source: backfilled
---

# fix(whatsapp): align mobile conversation and list headers

[#10164](https://github.com/macro-inc/macro/pull/10164), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

Open WhatsApp conversations used a padded, in-flow top bar on touch instead of the floating conversation chrome used by Channels. Back, identity and actions had different positioning and framing. The account list also reserved an unused header strip and missed safe-area spacing on tablets.

## Fix

- Put the open conversation's Back, provider icon/name, Share and details into `SplitHeaderLeft` / `SplitHeaderRight`, `StaticSplitLabel` and `HeaderIsland`; keep the desktop top bar.
- Preserve the shared split header on the nested chat route, while the account list omits it. Reserve its content inset once, including while loading.
- Cover list/chat chrome transitions, host the header slots in the functional fixture, and update the feature and interaction guides.
- Keep the earlier account-list header fix, align its loading title, and omit the iOS edge fade over that in-flow header.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/SplitPanel-frame-close.test.tsx`
- `apps/web/src/components/app/split-layout/tests/SplitPanel-header-targets.test.tsx`
- `apps/web/tests/functional/whatsapp-linked/fixture.tsx`
- `apps/web/tests/functional/whatsapp-linked/split-header-fixture.tsx`

## Prior art

_not recorded_
