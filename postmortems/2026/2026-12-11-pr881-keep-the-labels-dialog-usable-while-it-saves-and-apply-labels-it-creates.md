---
pr: 881
title: "fix(email): keep the labels dialog usable while it saves and apply labels it creates"
date: 2026-12-11
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailLabelManager.tsx"
  - "apps/web/src/features/email-view/email-labels.tsx"
  - "apps/web/src/lib/i18n/locales/en/email-views.ts"
  - "apps/web/src/lib/queries/email/label-mutations.ts"
  - "apps/web/src/lib/queries/email/nested-labels.test.ts"
  - "apps/web/tests/functional/email-labels.spec.ts"
  - "apps/web/tests/functional/email-labels/fixture.tsx"
  - "apps/web/tests/functional/email-labels/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-11-pr881-keep-the-labels-dialog-usable-while-it-saves-and-apply-labels-it-creates.md"
severity: user-facing
source: written
---

# fix(email): keep the labels dialog usable while it saves and apply labels it creates

[#881](https://github.com/macro-inc/macro-internal/pull/881), opened 2026-12-11.

## Symptom

While a label change saved, Mail's Labels dialog froze for 10 seconds or more with no sign of progress. Close and Escape did nothing, and keyboard focus fell out of the modal. A label created from a conversation's Labels dialog was not applied to that conversation.

## Root cause

`email-labels.tsx` passed the label mutation's single `isPending` into the manager. The manager natively disabled every control while any write ran, and the dialog ignored `onOpenChange` and disabled Close and the inbox picker. Native `disabled` on the focused control, and unmounting a form's focused control after its write, both send Chromium's focus to the page. The create path only called the create endpoint and never applied the label to the open conversation. Gmail writes wait on the per-mailbox write gate (#13748), which is why the freeze was long.

## Fix

Pending state is per label, following Mail's row saves (`createEmailRowActionState`). A saving row shows `aria-busy` and a spinner, its checkbox is read-only, and its buttons use `aria-disabled` and `data-disabled` and ignore presses. Everything else stays usable. Rename, delete and create hand focus to a deliberate target when their form closes, but only if focus was in the dialog when the write started and is now lost. The label mutation's create returns the new label's id, and the manager applies the new label in a conversation, as Gmail's **Label as → Create new** does.

## How it was found

The dev walk of #810 as the test accounts, using a mouse and the keyboard.

## Prevention

`apps/web/tests/functional/email-labels.spec.ts` mounts the real dialog against stubbed calls and holds each write. Its tests check that the saving row shows progress while the other rows, Close and Escape still work. They check that keyboard focus stays on the pressed control and inside the dialog through each write. They check that a created label is applied, even when the dialog closes before the label exists. They also check that a finished write leaves another label's form open and keeps focus in the dialog when the row is filtered out. The first four tests fail on main, and the last three fail on this PR's first version, which the review caught. `nested-labels.test.ts` covers the created label's id.

## Prior art

- #588 and #597: keep Remove, Save, Add and Retry pressable with `aria-disabled` and `data-disabled` while their save runs, so focus stays on them. This change applies the same pattern.
- #609: an `inert` wrapper also drops focus. Use dimming and `aria-busy` instead.
- #625: restore focus after a pending change only when nothing else holds it. That is the `focusLost` guard here.
- #635: per-item pending with `aria-busy`, and move focus before a control goes away.
- #12743: give every modal step a focus target, and keep Close available while a write is queued. This is the closest precedent for this dialog.
- #13748: Gmail label writes are paced by a per-mailbox gate with backoff, which explains the long wait.
- #810: introduced this dialog.
