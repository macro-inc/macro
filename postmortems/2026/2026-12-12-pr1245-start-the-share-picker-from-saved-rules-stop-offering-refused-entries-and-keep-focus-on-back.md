---
pr: 1245
title: "fix(crm): start the share picker from saved rules, stop offering refused entries, and keep focus on Back"
date: 2026-12-12
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/views/email-share-dialog.tsx"
  - "apps/web/tests/functional/crm-email-privacy.spec.ts"
  - "apps/web/tests/functional/crm-email-privacy/fixture.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-12-pr1245-start-the-share-picker-from-saved-rules-stop-offering-refused-entries-and-keep-focus-on-back.md"
severity: user-facing
source: written
---

# fix(crm): start the share picker from saved rules, stop offering refused entries, and keep focus on Back

[#1245](https://github.com/macro-inc/macro-internal/pull/1245), opened 2026-12-12.

## Symptom

In selective email sharing, still behind its flag:

- With sharing off but rules saved, **Set up rules** or **Edit** opened **Choose what to share** with nothing ticked, though the page listed the saved rules. Saving replaced them with whatever was ticked.
- A typed colleague's address showed its refusal, and under it **Add …** with "Future threads are shared". Pressing it was refused again, so nothing was added.
- **Back** from the picker to step one left keyboard focus on the page behind the dialog.

## Root cause

- One value, `saved`, meant two things: the rules the picker opens on, and the rules shared right now that Save compares against and an unticked row "stops". #1165 set it only while selected sharing was active, which is right for the second meaning and wrong for the first. When sharing is off, the rules stay in the policy and the picker dropped them.
- The **Add …** row was built from the parsed entry and whether a row already listed it. The refusal was checked only when the entry was added, so the row was offered for entries that could never be added.
- Back swapped the picker for step one in the same dialog. The Back button that had focus was unmounted and nothing took focus. Kobalte's dialog restores focus only when the dialog closes, not when its content changes.

## Fix

- `saved` holds the saved domain and address rules whenever there are any, in any mode, and decides the title and the starting selection. A separate `shared` holds them only while selected sharing is active, and decides the "Stops sharing" note, the unchanged check that holds Save, the Save label and the toast.
- The refusal is checked for the typed entry itself. A refused entry is never offered, Save turns off at once, and the reason shows as the field's error once typing pauses, or at once on Enter. An entry that matches a listed row is found, not refused. **Add …** waits while the correspondents read loads.
- The colleague check reads the correspondents query only once it has loaded. The live check runs on every keystroke, and reading a pending TanStack query's data suspends the nearest Suspense boundary, which would have replaced the settings page behind the dialog with its skeleton.
- Back focuses step one's chosen option in a microtask, only when focus was lost, and not on phones.

## How it was found

A dev walk of #1177 and #1200 as a test account found the Back focus loss and the unticked Edit. A screenshot from the same walk showed the refused **Add …** row. An independent review of the first version of this fix found the suspending read, a policy holding only rule kinds the picker doesn't show, the refusal flashing while a longer domain is typed, and a saved row's search being refused. All are fixed here.

## Prevention

`crm-email-privacy.spec.ts` covers:

- **Sharing off, rules saved:** from Set up rules and from step one, the picker opens as **Edit what you share** on the saved rules. **Save and share** is enabled with no change, there is no "Stops sharing" note, and saving keeps the rules and turns sharing on.
- **Refused entries:** an own-company address isn't offered and is refused with Save off, an allowed address and a domain only the server refuses keep their **Add …** row, and typing past a refused domain to a longer one never shows the refusal.
- **Back:** on desktop, focus lands on the chosen option. On a phone, focus is left alone.

The specs for the three reported defects and for the flash each failed before the change that made them pass. The fixture gains a sharing-off preset with rules saved.

## Prior art

- [#1165](https://github.com/macro-inc/macro-internal/pull/1165) (no postmortem): made the picker open on saved rules, but only while selected sharing was active, the condition this change splits.
- [#925](https://github.com/macro-inc/macro-internal/pull/925) `postmortems/2026/2026-12-11-pr925-keep-keyboard-focus-in-add-deal-after-choosing-a-company.md`: a step change inside a CRM dialog dropped focus to the page. Its fix moves focus in a microtask, only when focus was lost, and skips touch devices, the pattern Back follows here.
- [#1223](https://github.com/macro-inc/macro-internal/pull/1223) `postmortems/2026/2026-12-12-pr1223-keep-focus-in-who-can-see-this-while-try-again-reads.md`: content replaced inside an open dialog lost focus the same way.
- [#542](https://github.com/macro-inc/macro-internal/pull/542) `postmortems/2026/2026-12-10-pr542-return-focus-to-pipeline-actions-when-its-dialogs-close.md`: focus returns to the opener when a CRM dialog closes. This change covers a step change inside one, which that helper doesn't reach.
- [#1200](https://github.com/macro-inc/macro-internal/pull/1200) `postmortems/2026/2026-12-12-pr1200-refuse-sharing-rules-that-name-colleagues.md`: added the colleague refusal and the "Save stays off while the field holds one" rule. This change applies that refusal to the **Add …** offer, and gates its read of the correspondents query.
- [#1177](https://github.com/macro-inc/macro-internal/pull/1177) `postmortems/2026/2026-12-12-pr1177-keep-focus-close-the-host-on-review-and-leave-colleagues-out.md`: returned focus to Change after the picker closed, and put `internal_domains` on the correspondents read that the refusal uses.
- [#897](https://github.com/macro-inc/macro-internal/pull/897) `postmortems/2026/2026-12-11-pr897-rewrite-refuses-a-bare-first-name-and-cancel-drops-the-rules-draft.md` and [#520](https://github.com/macro-inc/macro-internal/pull/520) `postmortems/2026/2026-12-10-pr520-hide-the-saved-status-while-sharing-stops-and-name-rules-without-a-kind.md`: the policy settings' edit baseline (`beginEdit` / `discardEdit`), which Back still discards before returning to step one.
