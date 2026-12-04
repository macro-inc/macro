---
pr: 6074
title: "fix(email): keep selected signature text when pasting a URL"
date: 2026-08-31
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/SignatureEditor.tsx"
  - "apps/web/src/features/settings/pastedHyperlinkHref.test.ts"
  - "apps/web/src/features/settings/pastedHyperlinkHref.ts"
severity: user-facing
source: backfilled
---

# fix(email): keep selected signature text when pasting a URL

[#6074](https://github.com/macro-inc/macro/pull/6074), merged 2026-08-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

If you type a name or a call-to-action in your signature, select it, and paste a URL, those words stay. They become the hyperlink. Before, paste deleted the words and left only the URL.

That is the Gmail / WordPress paste. It is only for the Signature Editor, and only when the clipboard is exactly one `http://` or `https://` URL. A normal paste, a collapsed cursor, or a bare host like `Faith.tools` is unchanged.

## How it was found

_not recorded_

## Prevention

- [x] Settings → Email → expand a signature
- [x] Type a word, select it, paste `https://example.com` — the word stays and is a hyperlink
- [x] Select an existing hyperlink, paste a different URL — the words stay, the destination updates
- [x] Click with no selection, paste a URL — the URL is inserted as text
- [x] Select text, paste `example.com` or a sentence — paste still replaces
- [x] Save, then check compose or a sent draft: the original words are the clickable link


Made with [Cursor](https://cursor.com)

## Prior art

_not recorded_
