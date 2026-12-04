---
pr: 7804
title: "fix(settings): focus the name field when the API key and new tag dialogs open"
date: 2026-10-12
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/tags/TagEditorDialog.test.tsx"
  - "apps/web/src/features/property/tags/TagEditorDialog.tsx"
  - "apps/web/src/features/settings/ApiKeys.test.tsx"
  - "apps/web/src/features/settings/ApiKeys.tsx"
severity: user-facing
source: backfilled
---

# fix(settings): focus the name field when the API key and new tag dialogs open

[#7804](https://github.com/macro-inc/macro/pull/7804), merged 2026-10-12.

## Symptom

Opening **Settings → API Keys → Create key** or **Settings → Tags → New tag** put focus on the dialog's Close (X) button, so typing straight away fired keyboard shortcuts instead of entering a name. Kobalte's dialog focus scope focuses the first tabbable element on open (the header Close button), which overrode the input's `autofocus` attribute and the tag editor's `requestAnimationFrame` focus.

## Root cause

_not recorded_

## Fix

Both dialogs now handle `onOpenAutoFocus`: they cancel the default and focus the Name input, the same pattern `Team.tsx` already uses. The tag editor does this only in create mode, as before; edit mode keeps the default focus.

## How it was found

_not recorded_

## Prevention

- New `ApiKeys.test.tsx` and `TagEditorDialog.test.tsx` failed before the fix (focus was on `aria-label="Close"`) and pass after it. Existing tag and `Dialog` tests pass.
- `just check` and `bun run check` (tsc + biome) pass.
- Checked in the browser on the local stack: after opening each dialog, typing went straight into the Name field. This covered both "New tag" buttons on the Tags page.

[API key dialog with typed name](https://cursor.com/agents/bc-a2a1aebc-a524-48c6-bbce-a5a4bedafcd7/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fapi-key-name-focused.png)
[Create tag dialog with typed name](https://cursor.com/agents/bc-a2a1aebc-a524-48c6-bbce-a5a4bedafcd7/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fnew-tag-name-focused.png)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-a2a1aebc-a524-48c6-bbce-a5a4bedafcd7?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-a2a1aebc-a524-48c6-bbce-a5a4bedafcd7&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
