---
pr: 1541
title: "fix(crm): show New company's whole email note on phones"
date: 2026-12-14
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/views/create-company.tsx"
  - "postmortems/2026/2026-12-14-pr1541-show-new-companys-whole-email-note-on-phones.md"
severity: user-facing
source: written
---

# fix(crm): show New company's whole email note on phones

[#1541](https://github.com/macro-inc/macro-internal/pull/1541).

## Symptom

On a phone, the New company sheet cut its footer note off beside Create
Company: "Emails from this domain link t…" (or "Add contacts to the company
b…" before a domain is typed). Desktop showed the whole sentence.

## Root cause

The footer kept the note and the submit button on one row, and the note's
text was `truncate`. At 390 px the button keeps its width and the note gets
the remaining ~170 px, so the one-line text was clipped. A tooltip can't
recover it on touch.

## Fix

The footer wraps (`flex-wrap`), as the task, project and template composers'
footers do, and the note's text wraps instead of truncating. On a phone the
note takes its own row and Create Company moves below it, still right-aligned;
a note longer than the row (a long translation) wraps across lines. Desktop
keeps both on one row, unchanged.

## How it was found

Seen while shooting phone screenshots of the New company sheet for a mockup of
the dialog's property rows.

## Prevention

None added. Unit tests may not mount modals or assert classes (FE-55), and no
CI-run browser suite covers CRM dialogs; a layout spec would need a new suite
for one class. Checked in a browser instead at 1280×800 and 390×844, light and
dark, measuring that the note's text is never clipped and stays inside the
sheet, including with a note three lines long.

## Prior art

- [#8708](https://github.com/macro-inc/macro/pull/8708): the task composer's
  footer overflowed on phones; it gained `flex-wrap` so its actions wrap to
  their own row. Same remedy here.
- [#1153](https://github.com/macro-inc/macro-internal/pull/1153): in a phone
  composer row the one `min-w-0` text item beside fixed-width siblings is the
  one that collapses; give it its own line or an explicit share.
- [#13688](https://github.com/macro-inc/macro/pull/13688): a truncated summary
  in a one-row phone header lost its width when a sibling button was added.
