---
pr: 4444
title: "fix(email): blank line above injected signature, reply toolbar overlap, sticky dismiss"
date: 2026-07-02
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "rust/cloud-storage/email/src/domain/service/signature.rs"
  - "rust/cloud-storage/email/src/domain/service/signature/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): blank line above injected signature, reply toolbar overlap, sticky dismiss

[#4444](https://github.com/macro-inc/macro/pull/4444), merged 2026-07-02.

## Symptom

Three signature issues found testing #4442 end-to-end:

1. **No breathing room**: the backend injects the signature immediately below the last line of the message body — received emails read `hello` with the signature jammed right under it.
2. **Send button overlapping the signature bar** in the reply input: the bottom toolbar row had a fixed `h-9` (36px) with 10px of vertical padding, leaving 26px for the 30px send button; with `items-end` the extra 4px bled upward over the signature preview bar.
3. **Dismissed signature resurrecting**: pressing ✕ on the reply signature bar removed it, but it reappeared a second or two after typing resumed.

## Root cause

_not recorded_

## Fix

**`signature.rs` — spacer above the injected signature**
- `inject_signature` now wraps the signature as `<div class="macro-email-signature"><div><br></div>…</div>` — one Gmail-style blank line between message and signature.
- The spacer lives inside the marker div, so `strip_signature` (used for `include_signature: false` and re-send idempotency) removes it too — no stray blank lines accumulate on re-sends.
- The `text/plain` alternative already separates with `\n\n`, so it's untouched. Test added; all signature tests pass.

**`BaseInput.tsx` — toolbar overlap**
- The bottom toolbar row no longer has a fixed height: it sizes to its tallest child (the send button) with real top padding, so nothing bleeds over the signature bar. Compose was already flexible-height, which is why it didn't exhibit this.

**`BaseInput.tsx` — sticky dismiss**
- The "reset signature for each new reply" effect was keyed on `props.replyingTo()?.db_id` via `on(...)`, but Solid's `on` re-runs on any dependency update without comparing the derived value. Every debounced draft save refetched the thread, recreated `replyingTo` for the same message, and re-ran `setIncludeSignature(true)`.
- The reset is now gated on a `createMemo` of the `db_id`, which only propagates on a real value change — so ✕ sticks for the rest of that reply, and the signature still returns after an actual send (when `db_id` genuinely changes to the just-sent message).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
