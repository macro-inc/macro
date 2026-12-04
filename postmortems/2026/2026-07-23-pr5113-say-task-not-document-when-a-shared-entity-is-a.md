---
pr: 5113
title: "fix(notifications): say \"task\" not \"document\" when a shared entity is a task"
date: 2026-07-23
area: "notifications"
crates:
  - "model_notifications"
  - "web"
paths:
  - "apps/web/src/features/notifications/notification-metadata.ts"
  - "crates/model_notifications/src/metadata.rs"
  - "crates/model_notifications/src/metadata/test.rs"
severity: user-facing
source: enriched
---

# fix(notifications): say "task" not "document" when a shared entity is a task

[#5113](https://github.com/macro-inc/macro/pull/5113), merged 2026-07-23.

## Symptom

Push and in-app notifications for a shared task said the sender sent a document.

## Root cause

`DocumentMentionMetadata::format_title` and `getNotificationAction` hard-coded the document noun despite receiving the task subtype.

## Fix

`metadata.rs` and `notification-metadata.ts` choose task wording for the task subtype. Other document mentions retain the document wording.

## How it was found

A user reported the wording on a mobile push notification.

## Prevention

`document_mention_title_says_task_for_task_sub_type` in `crates/model_notifications/src/metadata/test.rs` covers task and non-task wording.

## Prior art

None found.
