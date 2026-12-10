---
pr: 611
title: "fix(crm): stop offering new entries to members without CRM access"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/block-database/component/DatabaseGrid.tsx"
  - "apps/web/src/features/crm/core/pipeline.test.ts"
  - "apps/web/src/features/crm/core/pipeline.ts"
  - "apps/web/src/features/crm/pipeline-adapter.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/pipeline.tsx"
  - "apps/web/src/features/database/README.md"
  - "apps/web/src/features/database/components/database-board.tsx"
  - "apps/web/src/features/database/core/api.ts"
  - "apps/web/src/features/database/core/timeline-record-menu.test.ts"
  - "apps/web/src/features/database/core/timeline-record-menu.ts"
  - "apps/web/src/features/database/primitives/database-controller.test.ts"
  - "apps/web/src/features/database/primitives/record-actions.ts"
  - "apps/web/src/features/database/views/database-board-view.tsx"
  - "apps/web/src/features/database/views/database-records-view.test.tsx"
  - "apps/web/src/features/database/views/database-records-view.tsx"
  - "apps/web/src/features/database/views/database-records.tsx"
  - "apps/web/src/features/database/views/database-timeline-view.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): stop offering new entries to members without CRM access

[#611](https://github.com/macro-inc/macro-internal/pull/611).

## Symptom

A member whose CRM access was turned off, editing a company or contact
pipeline shared with them, still saw each Board lane's **+** and **New**,
which opened an inline Add record card, and the table's blank row at the
bottom ("Company: Empty"), which on a phone sat under a footer counting one
record fewer than the rows shown. Anything typed there was refused by the
server, and so was the pipeline's Import CSV, which the same member was also
offered.

## Root cause

The pipeline hid its own Add deal and Add contact on a proven denial, but
still handed the shared database editor `editRows = canEdit()`, and the
editor had one switch for both editing rows and starting them. With no host
composer to hand off to, the board fell back to its generic inline card and
the table kept its draft row. The server checks that a new tracked row's
company or person is readable by the writer, which a denied member's never is.

## Fix

The editor's capabilities gain `addRows`, separate from `editRows`. With it
off, the table shows no blank row, board lanes no add or New (keyboard
included), the timeline no create, and rows no Duplicate, while existing rows
stay editable and movable. A tracked pipeline sets it from the member's CRM
access (`canAddPipelineEntries`), and its Import CSV follows the same rule;
generic pipelines and other databases set it to their edit permission, as
before.

## How it was found

A dev walk of the earlier pipeline-access fix, as a member without CRM access
in a pipeline shared at Can edit, on desktop and phone.

## Prevention

Records view tests show a table, a board and a timeline that may be edited
but not added to: no blank row, lane add, New, `n` shortcut, add hint or
Duplicate, and no write. A
pure test pins the pipeline rule (`canAddPipelineEntries`), and the timeline
menu test covers Duplicate.

## Prior art

- #12614: hid Add deal, Add contact and the CRM import for denied members,
  but left the editor's row capability at the pipeline's edit grant.
- #12737, #12752: hid Companies and People surface by surface; each pass
  missed a surface that assumed edit access meant CRM access.
- #5767: gated Open contact on both the flag and the team state, with a test
  per denied state.
