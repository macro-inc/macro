---
pr: 4718
title: "fix(email): prompt to edit signature on desktop when on mobile"
date: 2026-07-10
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/settings/SignatureSection.tsx"
  - "js/app/packages/block-email/component/compose/SignaturePreview.tsx"
severity: user-facing
source: backfilled
---

# fix(email): prompt to edit signature on desktop when on mobile

[#4718](https://github.com/macro-inc/macro/pull/4718), merged 2026-07-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Signature editing (the Quill editor) isn't supported on mobile, but the entry points still behaved as if it were. Editing is now desktop-only while the rest of the signature controls stay usable on mobile:

- **Settings > Connections**: the signature section still expands on mobile, but the editor is replaced with a placeholder card ("Update your signature on desktop."). The "Add to replies & forwards" toggle and the Remove button remain fully functional; Save is hidden since there's nothing to edit. The controls row stacks below the `sm` breakpoint so the toggle label no longer wraps against the buttons.
- **Compose/reply signature bar**: the (i) icon next to "Signature" was a hover-only tooltip, so it did nothing on touch. It's now hidden entirely on mobile (desktop hover tooltip unchanged).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
