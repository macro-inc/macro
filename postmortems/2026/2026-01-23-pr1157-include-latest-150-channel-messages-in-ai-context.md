---
pr: 1157
title: "fix: include latest 150 channel messages in AI context instead of oldest"
date: 2026-01-23
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/ai_tools/src/read.rs"
  - "rust/cloud-storage/comms_db_client/.sqlx/query-0d8ce94d378705522f09670658378808a603fd92d5415206114636d493a8a5b3.json"
  - "rust/cloud-storage/comms_db_client/.sqlx/query-2556c2cf7833c3f764cc6f34f482370e1e16f1024fe838445befdb0d4a9183ba.json"
  - "rust/cloud-storage/comms_db_client/.sqlx/query-3d0e27d34fbe55dfd6f96147d768cd70022c79223e41060fb79d61fe8e1c1971.json"
  - "rust/cloud-storage/comms_db_client/.sqlx/query-67809c28827bd163e23a02284f0e90f4649aa8d50d5fb4d088e01cfd25b59738.json"
  - "rust/cloud-storage/comms_db_client/.sqlx/query-6afd9b2962faea63afc99a8d075fab233f34c6165c59a22c10804d3141b2c5cf.json"
  - "rust/cloud-storage/comms_db_client/.sqlx/query-736b4d3f1ba6d173672bbac8e54b472b9f086d9a5a4784b71cc18c20098dd07c.json"
  - "rust/cloud-storage/comms_db_client/.sqlx/query-a07f0622de5a2491d3561e87eff3e856f48779041f64fee910a5dade485c25a8.json"
  - "rust/cloud-storage/comms_db_client/.sqlx/query-b128fe71ad8427cc37e6d0073c78ada6b4eb8c4866551479910c84e0003276e8.json"
  - "rust/cloud-storage/comms_db_client/.sqlx/query-ed2f2e964af409b89eceb93c1b4ee3364dbb75bdc22047789492b8f73b3e2491.json"
  - "rust/cloud-storage/comms_db_client/.sqlx/query-fbb7a67d2d807967ca1427760f257d85558674e7006c9421729aba9d6507cbfe.json"
  - "rust/cloud-storage/comms_db_client/src/messages/get_messages.rs"
  - "rust/cloud-storage/document_cognition_service/src/core/constants.rs"
severity: user-facing
source: enriched
---

# fix: include latest 150 channel messages in AI context instead of oldest

[#1157](https://github.com/macro-inc/macro/pull/1157), merged 2026-01-23.

## Symptom

AI reading a busy channel could miss its recent conversation.

## Root cause

`get_messages` applied its limit after ordering channel messages chronologically, so older messages filled the result.

## Fix

The SQL in `comms_db_client/src/messages/get_messages.rs` now limits the newest messages in a subquery and returns that subset chronologically. The read tool and channel transcript builder cap the result at 150 messages.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#314](https://github.com/macro-inc/macro/pull/314): Addressed context overflow in the AI read tool, where the channel transcript cap is enforced.
