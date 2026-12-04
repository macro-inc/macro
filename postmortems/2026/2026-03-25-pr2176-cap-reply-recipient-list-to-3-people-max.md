---
pr: 2176
title: "fix(email): cap reply recipient list to 3 people max"
date: 2026-03-25
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: backfilled
---

# fix(email): cap reply recipient list to 3 people max

[#2176](https://github.com/macro-inc/macro/pull/2176), merged 2026-03-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Caps the visible recipient count in the email reply "to" line to a maximum of 3 people, with remaining recipients shown as "+N more"
- The existing width-based responsive truncation still works for narrower screens — this just lowers the upper bound from unlimited to 3

## How it was found

_not recorded_

## Prevention

- [ ] Open an email thread with many recipients (e.g. a calendar invite with 15+ people)
- [ ] Verify the reply box "to" line shows at most 3 names followed by "+N more"
- [ ] Resize the window narrower and verify it still truncates below 3 when space is limited
- [ ] Open a thread with 1-3 recipients and verify no "+N more" appears

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
