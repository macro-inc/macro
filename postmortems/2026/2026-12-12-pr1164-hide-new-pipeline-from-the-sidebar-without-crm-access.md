---
pr: 1164
title: "fix(crm): hide New pipeline from the sidebar without CRM access"
date: 2026-12-12
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/crm/components/pipeline-sidebar.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/docs/product/crm.mdx"
severity: user-facing
source: written
---

# fix(crm): hide New pipeline from the sidebar without CRM access

## Symptom

A member whose CRM access was turned off saw "You don't have access to CRM",
and the Customers sidebar beside it still showed a Pipelines heading and a
greyed-out New pipeline, while Records, Lists and the CRM tools had gone. With
no pipeline shared with them, the heading had nothing under it, and New
pipeline did nothing when pressed.

## Root cause

The sidebar gates Records, Lists, the create menu and the tools on the denied
state, but the Pipelines section stays for denied members on purpose, since
pipelines shared with them remain usable. Its New pipeline row was only
disabled (creating needs proven access), not removed, and the section had no
rule for having nothing to list.

## Fix

`PipelineSidebar` takes the denied state from the workspace. While denied it
drops New pipeline, and drops the whole section unless it has pipelines to
list, a load under way or a failed load to retry. Desktop and the phone
sidebar sheet share the component.

## How it was found

Screenshots from the #1158 dev walk showed the denied workspace with the
empty Pipelines heading and the disabled New pipeline.

## Prevention

The README's shared-pipeline paragraph states the rule. No unit test: the
change is show/hide of two pieces of JSX, verified on screen on desktop and
phone.

## Prior art

- #611 stopped offering new entries in shared pipelines to members without CRM
  access (Board add, the table's blank row, Import CSV): hide write affordances
  the server refuses rather than leave them live. This is the same rule for
  the sidebar's create row.
- #12614 decided denied members keep pipelines shared with them and lose the
  CRM's create actions there.
- #13355 keeps shared pipelines navigable after a revoke, which is why the
  section stays when pipelines are listed.
