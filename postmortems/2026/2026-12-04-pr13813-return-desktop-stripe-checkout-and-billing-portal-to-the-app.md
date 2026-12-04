---
pr: 13813
title: "fix(billing): return desktop Stripe checkout and billing portal to the app"
date: 2026-12-04
area: "billing"
crates:
  - "web"
paths:
  - "apps/web/desktop-return.html"
  - "apps/web/vite.base.ts"
  - "apps/web/src/lib/core/desktop-return/browser-return-url.ts"
  - "apps/web/src/lib/core/desktop-return/desktop-return-page.ts"
  - "apps/web/src/lib/core/desktop-return/desktop-return-page.test.ts"
  - "apps/web/src/lib/service-clients/service-stripe/client.ts"
  - "apps/web/src/features/settings/Billing.tsx"
  - "apps/web/src/features/onboarding/core/checkout.ts"
  - "apps/web/src/features/onboarding/core/checkout.test.ts"
  - "apps/web/src/features/onboarding/create-app-onboarding-context.ts"
  - "apps/web/src/features/onboarding/primitives/plan-confirmation.ts"
  - "apps/web/src/features/onboarding/primitives/plan-confirmation.test.ts"
  - "apps/web/src/features/onboarding/views/plan-step.tsx"
  - "docs/agent-guide/onboarding.md"
  - "apps/web/src/features/paywall/AiUsageLimitDialog.tsx"
  - "apps/web/src/features/usage/usage.tsx"
  - "apps/web/AGENTS.md"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: written
---

# fix(billing): return desktop Stripe checkout and billing portal to the app

[#13813](https://github.com/macro-inc/macro/pull/13813).

## Symptom

After finishing Stripe checkout or the billing portal started from the desktop
app, the browser never returned to the app; from Settings → Billing it landed
on a dead localhost page.

## Root cause

Desktop runs Stripe in the system browser and only registers `macro://`. The
Billing checkout's default return URL and the Billing and onboarding Manage
return URLs came from `window.location`, the webview origin (`tauri://localhost`),
which the browser can't open. Onboarding checkout and Settings → Usage used the
web origin, which loads the web app in the browser instead of the desktop app.

## Fix

`browserReturnUrl(<app route>)` builds every Stripe return URL. On desktop it
points at `/app/desktop-return.html` on the web origin, which opens
`macro:///<route>` with the route's query and keeps a Return to Macro link;
elsewhere it is `<web origin>/app/<route>`. The existing handlers
(`subscriptionSuccess` in BasePath, onboarding's `parseCheckoutReturn`) read
the query as before. The onboarding plan step stays mounted on desktop while
checkout runs, so `createPlanConfirmation` now reads the return reactively and
confirms it once whenever it arrives, instead of only at mount.

## How it was found

Code inspection of the Stripe return URLs against the desktop navigation
plugin and deep-link config; the report's recording was titled as a redirect
to localhost.

## Prevention

`desktop-return-page.test.ts` round-trips each Stripe route through the page to
its `macro:///` link; `plan-confirmation.test.ts` confirms a success that
arrives after the plan step mounted. `apps/web/AGENTS.md` says to build Stripe return URLs with
`browserReturnUrl`, never `window.location.origin`.

## Prior art

- [#9350](https://github.com/macro-inc/macro/pull/9350): GitHub consent returned to `http://tauri.localhost`; fixed with a `macro:///` callback.
- [#12685](https://github.com/macro-inc/macro/pull/12685), [#12723](https://github.com/macro-inc/macro/pull/12723): desktop inbox consent ends on `inbox-link-return.html`, which hands off to `macro:///`; this page follows it.
- [#12783](https://github.com/macro-inc/macro/pull/12783): moved desktop onboarding checkout returns to the web origin, which stopped the dead page there but never reopened the app.
