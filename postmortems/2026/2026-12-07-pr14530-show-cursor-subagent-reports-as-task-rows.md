---
pr: 14530
title: "fix(agents): show Cursor's subagent reports as task rows, not prompts"
date: 2026-12-07
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/browser-test/README.md"
  - "apps/web/src/features/block-agent/browser-test/cursor-task.browser.e2e.ts"
  - "apps/web/src/features/block-agent/browser-test/cursor-task.html"
  - "apps/web/src/features/block-agent/browser-test/cursor-task.tsx"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
  - "apps/web/src/features/block-agent/state/notification-message.test.ts"
  - "apps/web/src/features/block-agent/state/notification-message.ts"
severity: user-facing
source: written
---

# fix(agents): show Cursor's subagent reports as task rows, not prompts

[#14530](https://github.com/macro-inc/macro/pull/14530), opened 2026-12-07.

## Symptom

In a Cursor Cloud agent session, Cursor's own report that a background
subagent had finished showed in the viewer's prompt bubble, raw XML and the
instruction to the agent included, as if the viewer had typed it.

## Root cause

When a subagent finishes, Cursor starts a new run itself, with a prompt it
writes: a `<timestamp>`, a `<system_notification>` with no `source` holding
one `<task>` report, and a `<user_query>` telling the agent to follow up.
Macro mirrors runs started outside it, so the adapter emits that prompt as a
user message chunk and the fold records a user turn with no user. The web's
`isNotificationMessage` only recognized messages made entirely of
`<system_notification source=…>` blocks, so the wrapped, sourceless report
fell through to the prompt bubble, which is drawn as the viewer's.

## Fix

`notificationMessageParts` turns each `<task>` in a sourceless notification,
in a message nobody sent, into a `task_notification` part: the row a Claude
Code task report renders. It reads only the fields before a task's `detail:`,
which is the subagent's own output. Sourced notifications keep their card,
also inside Cursor's wrapper. A prompt a person sent, or text around the
envelope, stays a prompt.

## How it was found

User report with a session id; the session's raw log showed the frames came
from a run Cursor started after a subagent finished.

## Prevention

`state/notification-message.test.ts` covers the report, failed, stopped and
other-kind tasks, tags quoted in a task's output, report-shaped prompts a
person sent, and look-alikes that stay prompts.
`browser-test/cursor-task.browser.e2e.ts` checks on desktop and phone widths
that the report renders as one task row and no prompt bubble.

## Prior art

- [#9065](https://github.com/macro-inc/macro/pull/9065) postmortems/2026/2026-10-28-pr9065-show-claude-code-task-reports-as-system-rows-not.md: harness-written task reports must render as task rows, not prompts; this reuses that row for Cursor.
- [#7239](https://github.com/macro-inc/macro/pull/7239): Cursor `<system_notification>` events are recognized by their text in the web and rendered as cards; that check required a `source` and no wrapper, which Cursor's subagent reports do not have.
