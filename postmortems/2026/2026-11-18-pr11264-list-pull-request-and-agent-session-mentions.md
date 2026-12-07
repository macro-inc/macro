---
pr: 11264
title: "fix(notifications): list pull request and agent session mentions under Mentions"
date: 2026-11-18
area: "notifications"
crates:
  - "notification_inbox"
paths:
  - "crates/notification_inbox/AGENTS.md"
  - "crates/notification_inbox/src/domain/models.rs"
  - "crates/notification_inbox/src/domain/rows.rs"
  - "crates/notification_inbox/src/domain/rows/test.rs"
  - "crates/notification_inbox/src/domain/service/test.rs"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: enriched
---

# fix(notifications): list pull request and agent session mentions under Mentions

[#11264](https://github.com/macro-inc/macro/pull/11264), merged 2026-11-18.

## Symptom

Mentions in pull requests or agent session prompts were hidden by the Mentions filter and survived a clear of that filter.

## Root cause

The notification inbox's `also_listed_as` mapping did not include those event kinds as discussion mentions.

## Fix

Return `DiscussionMention` for pull request and agent rows whose visible notifications include a mention. Keep their primary row type and reuse the existing filter and clear rules.

## How it was found

_not recorded_

## Prevention

`notification_inbox/src/domain/rows/test.rs` checks row classification, and `domain/service/test.rs` checks clearing mentions.

## Prior art

- [#11232](https://github.com/macro-inc/macro/pull/11232): Added listing of replies under Mentions through the same mechanism.
- [#11242](https://github.com/macro-inc/macro/pull/11242): Made the web clear match secondary row categories.
