---
pr: 8707
title: "fix(notifications): keep persistent prompts off popovers and the touch composer"
date: 2026-10-24
area: "notifications"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
  - "apps/web/src/lib/core/component/Toast/browser-test/index.html"
  - "apps/web/src/lib/core/component/Toast/browser-test/main.tsx"
  - "apps/web/src/lib/core/component/Toast/browser-test/playwright.config.ts"
  - "apps/web/src/lib/core/component/Toast/browser-test/prompt.browser.e2e.ts"
  - "apps/web/src/lib/core/component/Toast/browser-test/vite.config.ts"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(notifications): keep persistent prompts off popovers and the touch composer

[#8707](https://github.com/macro-inc/macro/pull/8707), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

The Enable Browser Notifications prompt covered two controls during the October 23 walkthrough on dev: the Going? Yes/Maybe/No row of the desktop event popover (popover y 515–870, prompt y 780–868) and the `.ics` attachment pill of the phone's full-screen email composer opened by Forward by email.

#8641 made the phone prompt region step aside while an element with `aria-modal=true` is open. Only corvu drawers set that attribute. Kobalte popovers and dialogs carry `role="dialog"` without `aria-modal`, so the rule never fired for the desktop event popover, any desktop dialog, or the phone's full-screen reply composer (a fullscreen Kobalte dialog). The desktop prompt region had no rule at all. The new-email composer on touch is a full-frame pane rather than a dialog, so no overlay selector could catch it.

## Fix

Both prompt regions (`prompt-region`, `mobile-prompt-region`) now hide while the body contains an open dialog layer or a presented surface that holds prompts:

```
body:has([role=dialog], [role=alertdialog], [data-holds-prompts]:not([inert] *))
```

- `role=dialog` covers Kobalte Popover and Dialog content and corvu drawers (their default role); `role=alertdialog` covers Kobalte's AlertDialog. Tooltips, menus and hover cards use other roles, so they don't hide the prompt.
- `data-holds-prompts` is set by the touch new-email composer. It sits next to the empty bottom accessory slot the composer already claims so the New button cannot float over the message. A holder inside an inert pane (a phone pane behind the presented one) does not count.
- The prompt comes back as soon as the layer closes. It is persistent, so stepping aside loses nothing. Transient toasts and reminder regions are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/Toast/browser-test/index.html`
- `apps/web/src/lib/core/component/Toast/browser-test/main.tsx`
- `apps/web/src/lib/core/component/Toast/browser-test/playwright.config.ts`
- `apps/web/src/lib/core/component/Toast/browser-test/prompt.browser.e2e.ts`
- `apps/web/src/lib/core/component/Toast/browser-test/vite.config.ts`

## Prior art

_not recorded_
