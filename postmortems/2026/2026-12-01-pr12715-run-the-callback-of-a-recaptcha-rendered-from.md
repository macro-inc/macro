---
pr: 12715
title: "fix(teammate): run the callback of a reCAPTCHA rendered from script"
date: 2026-12-01
area: "teammate"
crates:
  - "teammate"
paths:
  - "docs/design/agent-teammates-captcha.md"
  - "packages/teammate/behavior/capabilities/captcha/DESIGN.md"
  - "packages/teammate/behavior/capabilities/captcha/page.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/chromium.test.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/fixture.ts"
severity: user-facing
source: backfilled
---

# fix(teammate): run the callback of a reCAPTCHA rendered from script

[#12715](https://github.com/macro-inc/macro/pull/12715), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

On a dev agent teammate, CapSolver returned a valid token for a sign-up page's reCAPTCHA (v2 Enterprise), and the solver filled `g-recaptcha-response`, but the page never accepted it: the checkbox stayed unticked and its Continue button stayed disabled, even after Enter. The agent observed `injected`. That page renders its widget from script (`grecaptcha.render(element, { sitekey, callback })`), so the DOM names no `data-callback`, and the solver only ever ran a `data-callback`. The page enables its button only from that callback.

The old starter-agent template that existing teammates still run has the same data-callback-only path.

## Fix

- `captcha/page.ts` `injectToken`: when the widget names no `data-callback`, find the widget's callback in reCAPTCHA's own config (`___grecaptcha_cfg.clients`, walked a few levels deep over plain objects, skipping DOM nodes and windows, matched by site key; a string callback resolves as a global name) and run it with the token, keeping its `this`. A `data-callback` still wins when present.
- For reCAPTCHA v2, `grecaptcha.getResponse` (and `enterprise.getResponse`) answer the token, since pages often read it on submit instead of the field. Only params whose `sitekey` is the challenge's are taken, each callback runs once, and the walk is limited to v2.
- Fixture `/recaptcha-render-callback` shaped like that page: no `data-callback`, the callback only in a minified-looking config with a DOM node inside, Continue enabled only by it. A decoy callback without a site key sits beside it. The Chromium test checks the button is enabled, the callback ran once with the token and saw it from `getResponse`, and the decoy never ran; it fails without the fix (`continueDisabled: true`, no token).
- Captcha `DESIGN.md` and `docs/design/agent-teammates-captcha.md` say where the callback comes from.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/captcha/test/chromium.test.ts`

## Prior art

_not recorded_
