---
pr: 1030
title: "fix(agents): keep the mobile dock beside a wide touch conversation list"
date: 2026-12-11
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/AGENTS.md"
  - "apps/web/src/features/agents-view/components/AgentSessionPane.tsx"
  - "postmortems/2026/2026-12-11-pr1030-keep-the-mobile-dock-beside-a-wide-touch-conversation-list.md"
severity: user-facing
source: written
---

# fix(agents): keep the mobile dock beside a wide touch conversation list

[#1030](https://github.com/macro-inc/macro-internal/pull/1030).

## Symptom

On a wide touch pane, such as a tablet in full screen, opening the Agents view with a conversation restored showed the conversation beside its list with no mobile dock. The Agents view has no Back control, so the app had no navigation until it was relaunched.

## Root cause

`AgentSessionPane` always mounted an empty dock `FloatRegion`, which hides the dock, on the assumption that a session fills its pane the way a standalone session (`BlockAgent`) does and has its own Back. On a wide touch pane the session is instead an inline preview beside the list, part of a top-level view, so hiding the dock removed the only way out.

## Fix

The pane's dock `FloatRegion` is active only when the session is not shown as an inline preview (`useInlinePreviewLayout()` is false). Beside the list the dock stays, under the session's floating composer, as on the new-conversation page. Standalone sessions keep hiding it.

## How it was found

Using the app on a tablet in full screen.

## Prevention

The Agents workspace `AGENTS.md` gotcha now says to hide the dock only in full-pane session hosts, never beside a wide touch list. No automated test was added: the dock's visibility comes from `FloatRegionHost` and the inline-preview layout together, and the Agents view tests render neither.

## Prior art

- #8634 (`2026-10-23-pr8634-keep-the-phone-new-button-off-the-full-screen.md`) established suppressing a float default with an empty `FloatRegion`, the pattern this pane used unconditionally.
- #14396 (`2026-12-06-pr14396-contextual-mobile-create-button-across-crm-views.md`) fixed CRM float regions that behaved differently on wide touch tablets than on phones; it tested phone, wide touch and desktop sizes separately.
