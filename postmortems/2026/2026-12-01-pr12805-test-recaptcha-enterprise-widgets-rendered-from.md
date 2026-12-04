---
pr: 12805
title: "fix(teammate): test reCAPTCHA Enterprise widgets rendered from script, and trace what applying a token did"
date: 2026-12-01
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/captcha/index.ts"
  - "packages/teammate/behavior/capabilities/captcha/mcp.ts"
  - "packages/teammate/behavior/capabilities/captcha/page.ts"
  - "packages/teammate/behavior/capabilities/captcha/solve.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/chromium.test.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/fixture.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/run.test.ts"
severity: user-facing
source: backfilled
---

# fix(teammate): test reCAPTCHA Enterprise widgets rendered from script, and trace what applying a token did

[#12805](https://github.com/macro-inc/macro/pull/12805), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

A teammate's sign-up stalled on a check like this: the token went in, but Continue stayed disabled. Main's callback lookup (#12715) handles this page shape. I checked it against the real `enterprise.js` laid out the same way. The teammate that stalled was running a computer image built from main before #12715 merged. This PR keeps the case covered and makes the next one visible in the trace.

## Fix

- **Regression fixture for a reCAPTCHA Enterprise sign-up page.** The page renders the widget from script (`grecaptcha.enterprise.render(div, { sitekey, callback })`, `render=explicit`), so the DOM has no `data-sitekey` or `data-callback`, only the anchor frame. Continue is enabled only by the callback, which reads `grecaptcha.enterprise.getResponse()`. The fixture copies that shape, with the callback at `___grecaptcha_cfg.clients[0].S.S`, the depth real `enterprise.js` uses. The Chromium test checks that the solve finds the widget by its frame, runs the callback once, that `getResponse()` returns the token, and that Continue enables.
- **`captcha.apply` attributes:** `captcha.enterprise`, `captcha.fields_filled`, `captcha.callback` (ran / threw / missing / none), `captcha.callback_from` (dataCallback / config / none), `captcha.callbacks_found`, `captcha.execute_answered`. Before this, a token that went in without reaching the page's callback looked the same in a trace as one that did.
- **`captcha.opencode_run` gets `captcha.after_last_tool_ms`:** the time from the last tool answer to the solver's exit. The MCP server now stamps each recorded attempt with `answeredAt`. OpenCode can sit idle there for over a minute, and no span covered that time.

## How it was found

_not recorded_

## Prevention

- `bun test behavior/capabilities/captcha` with Chromium: 36 pass.
- `bun run check` in packages/teammate: typecheck and 876 tests pass.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
