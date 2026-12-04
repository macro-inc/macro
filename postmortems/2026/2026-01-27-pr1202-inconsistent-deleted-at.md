---
pr: 1202
title: "fix(dss|properties): inconsistent deleted at"
date: 2026-01-27
area: "dss|properties"
crates: []
paths:
  - "js/app/packages/service-clients/service-storage/generated/schemas/documentMetadata.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/documentMetadataDeletedAt.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/index.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/soupChat.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/soupChatDeletedAt.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/soupDocument.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/soupDocumentDeletedAt.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/soupProject.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/soupProjectDeletedAt.ts"
  - "js/app/packages/service-clients/service-storage/generated/zod.ts"
  - "js/app/packages/service-clients/service-storage/openapi.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-0c36658e4c00abbd672fd1fa7934cb81f5065482c471fffa2bf248f73782a87c.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-1435acbba365796ddcb6ddbef86f4ebf664cffc44082996f6b60a60373c28f75.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-63492b018803ce26db5891964a0f52f37d2f54bd8243265c6561f4423af8617c.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-80d20d5b664dbbb320a52bf47f134534f93906716e415c54b6e3b30834973bc7.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-915c50350c5513c6e1ba12eae31520046ac0e7e882d9c5ec76a3578ae4bc7d50.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-9cd40fbb1ade51e9e0d49792839d1a363cada017252a6f653c2272608189bcc4.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-c9fce1ac31e4e4f9992809c650e85fe45f4dc1e66d4b5a846c734b308c74fa70.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-cc55e105bd5f6916a779d57ed7e4379c7fdaca83a33355842cf8b0b29d25a517.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-f2d5d7aea9918978cd69c14f8afe24156c2fa387e001ee8eaf57e4a70a106069.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-fcd4b67db8a3a8de51b0bb55880c5934f900adbadcc5549165e709cb1cd345b5.json"
  - "rust/cloud-storage/macro_db_client/src/convert/mod.rs"
  - "rust/cloud-storage/macro_db_client/src/document/copy_document/mod.rs"
  - "rust/cloud-storage/macro_db_client/src/document/create_blank_docx.rs"
  - "rust/cloud-storage/macro_db_client/src/document/get_all_documents.rs"
  - "rust/cloud-storage/macro_db_client/src/document/get_document.rs"
  - "rust/cloud-storage/macro_db_client/src/document/get_user_documents.rs"
  - "rust/cloud-storage/macro_db_client/src/document/save_document.rs"
  - "rust/cloud-storage/macro_db_client/src/item_access/get.rs"
  - "rust/cloud-storage/model/src/document/mod.rs"
  - "rust/cloud-storage/models_soup/src/chat.rs"
  - "rust/cloud-storage/models_soup/src/document.rs"
  - "rust/cloud-storage/models_soup/src/project.rs"
  - "rust/cloud-storage/properties/src/domain/error.rs"
  - "rust/cloud-storage/properties/src/domain/ports.rs"
  - "rust/cloud-storage/properties/src/domain/service.rs"
  - "rust/cloud-storage/properties/src/domain/service_impl/mod.rs"
  - "rust/cloud-storage/properties/src/outbound/permission_service.rs"
  - "rust/cloud-storage/properties_db_client/.sqlx/query-0893292d05dc339bc516ddc4e2e27ee0f730dd38e1d82bd2a049d38cb7abb275.json"
  - "rust/cloud-storage/properties_db_client/src/document_metadata/get.rs"
  - "rust/cloud-storage/properties_service/src/api/permissions.rs"
  - "rust/cloud-storage/properties_service/src/api/properties/entities/get.rs"
  - "rust/cloud-storage/properties_service/src/api/properties/entities/set.rs"
  - "rust/cloud-storage/search_processing_service/src/process/document/raw_document.rs"
  - "rust/cloud-storage/soup/.sqlx/query-05426b40fd7dcdd72313998a69a8bc0f91a8b33ca4727a8d6308cc67b7f729a2.json"
  - "rust/cloud-storage/soup/.sqlx/query-1b324f7419bf6620c5eae611b237ee202fb2b3b011422dc27f351a2c3d10813c.json"
  - "rust/cloud-storage/soup/.sqlx/query-35aa1ada3371fd09902d19b1218c2034a348d30889a11f28b98a9e4a0daf4525.json"
  - "rust/cloud-storage/soup/.sqlx/query-3e259ea5cbdcfae4334cb0125de6423fa95a0c127fbeba0a59d7096b0177c072.json"
  - "rust/cloud-storage/soup/.sqlx/query-3f3b5a5d8734e3748d4e29d64cfa89baff99dae621e7cbd7a10017beec9485c8.json"
  - "rust/cloud-storage/soup/.sqlx/query-41682a8f6e1e2fb8836f76ca3ceab5fe676b45c9942ec0c99486c03e52733a47.json"
  - "rust/cloud-storage/soup/.sqlx/query-4df1044ff7642fbea4254b739c0ca0d8a5cc652dcec4e22d9eaf01f3cd5da22d.json"
  - "rust/cloud-storage/soup/.sqlx/query-5fabf029c6dd06505963dab2b60eccb8ea77088f535970dbcf5f80d57a9a4c5b.json"
  - "rust/cloud-storage/soup/.sqlx/query-63c1f6167cbc12ae74d080e0079e3394e70746aedb30a75958096f70ff526a08.json"
  - "rust/cloud-storage/soup/.sqlx/query-732141210551d42218ce027266c6dfa3dd1f0ddb2c37493ed1235fe488073d89.json"
  - "rust/cloud-storage/soup/.sqlx/query-7ae5368ee01e670dcc9804096f3d3e9dcab6dcebcb601bfb1ed190dbda0ff37f.json"
  - "rust/cloud-storage/soup/.sqlx/query-827b998f442f5f6cb6ff85dc35f01c5782128a4cb9a020e22ab83a24a6c2b4f5.json"
  - "rust/cloud-storage/soup/.sqlx/query-8deba8192e4d2c9e483de10142ec78795082cc722c3f8791b993ecc396ad5fbf.json"
  - "rust/cloud-storage/soup/.sqlx/query-9e45ba072fbc5266f7edba0fecb99d19192e10139d6ea089be4a3a4a7923361c.json"
  - "rust/cloud-storage/soup/.sqlx/query-9ec774ab99220caf9d64207c5546aed513a93a52ef3438c3f67485ef1ebe12c2.json"
  - "rust/cloud-storage/soup/.sqlx/query-a56dc6f0b90365d68c54ed6af215902f2635372800d9994d89a18c19c11cb69f.json"
  - "rust/cloud-storage/soup/.sqlx/query-b370ac2ac7ace6911ff13454d24ff42b906dcc72b2fb4bcd783b8cb7c06ceab4.json"
  - "rust/cloud-storage/soup/.sqlx/query-b9570b07121de0df914dd0579cc92a5e92973cf114526f80dbe7ab714493090b.json"
  - "rust/cloud-storage/soup/.sqlx/query-be27b72f7077a2c90876e68ab617a2c6fc2d39f2c114ad027b7c0dec7f58502a.json"
  - "rust/cloud-storage/soup/.sqlx/query-c12b511f8fbe853ce8e5489db2468ee8a07030cb234bc0a10bc014c493b8e9c2.json"
  - "rust/cloud-storage/soup/.sqlx/query-c6f8bb6a2a9cda820cf54efb5e4ff8b048d735cfcc23716612f2ee66a8c7151c.json"
  - "rust/cloud-storage/soup/.sqlx/query-dc836e7dd12a3df4a05ba072af32cb1aca7d6b8c20e636adff6fb3977577e62a.json"
  - "rust/cloud-storage/soup/.sqlx/query-e0b90388e3a9f7dbd1e6586cb0633b0d2d39d64dcc88a0f0c5cd310303e7dc92.json"
  - "rust/cloud-storage/soup/.sqlx/query-e3502d4611d734fa9d27c17c3adb0785d06317da255894345de287a654f24fc3.json"
  - "rust/cloud-storage/soup/.sqlx/query-e4f5c5a2a3a154e5b4be0cdce5d53199f09d18221d9ffd1e0bfd055b4d3da066.json"
  - "rust/cloud-storage/soup/.sqlx/query-edce1ca1979c9bd7c42f7e89d80a8d25037d25951b1f406dddb8d62cc13f74f0.json"
  - "rust/cloud-storage/soup/.sqlx/query-ffc5c6bdbf1439c09a27570cf67ce180d79d89950f58e96cc7ea62e5c5156439.json"
  - "rust/cloud-storage/soup/src/domain/service/tests.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/by_cursor.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/by_ids.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/unexpanded/by_cursor.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/unexpanded/by_ids.rs"
severity: user-facing
source: enriched
---

# fix(dss|properties): inconsistent deleted at

[#1202](https://github.com/macro-inc/macro/pull/1202), merged 2026-01-27.

## Symptom

The properties service handled access to deleted entities inconsistently.

## Root cause

_not recorded_

## Fix

The item lookup adds `get_owner_and_deleted` to return ownership and deletion status together for documents, chats, and projects. `DocumentMetadata` gains `deleted_at`, and document reads populate it from `deletedAt`.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/soup/src/domain/service/tests.rs` updates its fixture for the new metadata field.

## Prior art

None found.
