---
pr: 10566
title: "fix(email-compose): stop the iOS picker from dropping attached files"
date: 2026-11-12
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/directive/fileSelector.test.ts"
  - "apps/web/src/lib/core/directive/fileSelector.ts"
severity: user-facing
source: backfilled
---

# fix(email-compose): stop the iOS picker from dropping attached files

[#10566](https://github.com/macro-inc/macro/pull/10566), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

On the native iOS app, picking a photo or file from the email composer's
Attach button (new email, reply, forward) could do nothing: no attachment,
no error.

`fileSelector` opens the picker on an `<input type="file">` it creates on
each click and never adds to the page. Since #9270 nothing else references
that input, so the WebView may garbage-collect it while the picker is open.
When it does, WebKit drops the picker's result: `change` never fires. The
iOS photo and file pickers stay open long enough for a collection to happen.
The channel composer is unaffected because its inputs are rendered in the DOM.

Reproduced in the native app's WKWebView on the iOS Simulator, driven over
the Web Inspector protocol:

| Picker input | GC load while picking | Result |
| --- | --- | --- |
| detached (current) | none | file delivered |
| detached (current) | `Heap.gc` | dropped |
| detached, real reply composer Attach | JS allocation churn | dropped (2/2) |
| in the document | `Heap.gc` | file delivered |
| in the document | JS allocation churn | file delivered |
| in the document, real reply composer Attach | churn + `Heap.gc` | attached and uploaded |

The upload path was checked too: in the same app, add-attachment, the S3 PUT
through the native HTTP plugin and complete all succeed, and an upload
failure already shows "Failed to save attachments".

Task: https://macro.com/app/task/01a1d0c2-26b8-7747-89fc-e3f6c9908143

## Fix

- `fileSelector` appends its hidden input to `document.body` before
  opening the picker and removes it on `change` or `cancel`. The input's
  own click stops propagating, so document-level handlers never see it.
  #9270's guarantees (a fresh input per click, no cleanup that unhooks an
  open picker, results dropped when the control is gone) still hold.
- A jsdom test checks that the input is in the document while the picker is
  open and gone after it answers; it fails without the fix.
- `apps/web/AGENTS.md` records the WebKit gotcha.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/directive/fileSelector.test.ts`

## Prior art

_not recorded_
