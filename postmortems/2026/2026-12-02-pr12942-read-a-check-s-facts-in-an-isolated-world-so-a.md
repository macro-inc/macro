---
pr: 12942
title: "fix(teammate): read a check's facts in an isolated world, so a page can't fake its widget gone"
date: 2026-12-02
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/captcha/DESIGN.md"
  - "packages/teammate/behavior/capabilities/captcha/isolated.ts"
  - "packages/teammate/behavior/capabilities/captcha/page.ts"
  - "packages/teammate/behavior/capabilities/captcha/solve.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/chromium.test.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/fixture.ts"
severity: user-facing
source: backfilled
---

# fix(teammate): read a check's facts in an isolated world, so a page can't fake its widget gone

[#12942](https://github.com/macro-inc/macro/pull/12942), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The plain captcha solve decides what a check is, and whether it's gone after the token, from facts it reads off the page. It used to read them in the page's own world, so a hostile page could rewrite its own built-ins after the token and make its widget look gone. The solve then reported `solved`. Those readings now run in a DevTools isolated world, which has its own built-ins.

- **`isolated.ts`** (new). `inIsolatedWorld(page, functionSource, values)` creates an isolated world in the page's main frame (`Page.createIsolatedWorld`) and runs the function there with `Runtime.callFunctionOn`. It returns the result by value. A world whose frame navigated away throws, the same way a page evaluate does.
- **`readFacts`** (`page.ts`) now goes through it for everything `detect` reads: widgets and their `data-` attributes, markers, scripts and the title. The frame list is Playwright's frame tree, which comes from the browser, not from the page's DOM.
- **`solve.ts` `apply`** reads the page after the token through the same helper, so "challenge gone" and "navigated" are decided on isolated readings:
  - a check whose own frame the browser still lists isn't gone, whatever its DOM says;
  - "navigated" means a new document loaded (the main frame's loader id changed), never a `pushState`.
- **`injectToken`** still fills the fields and runs the widget's callback in the page's world, because the callback is the page's own. The number of fields holding the token, which decides `injected` against `stillChallenged`, is now counted in the isolated world. If the callback submits the form, the result is kept and the count is marked unread.
- **`NavigatedAway`** is the one error the helper uses to say the page moved on in the middle of a read.

**Limit.** The page still owns its DOM. A widget with no frame of its own (bare markup, as in this PR's fixtures) that the page really removes reads as gone. Real widgets have frames, and those count.

When #12858 (the model fallback) rebases onto main, its control classifier will switch to this same helper, so the two paths never diverge.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/captcha/test/chromium.test.ts`

## Prior art

_not recorded_
