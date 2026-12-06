---
pr: 1200
title: "fix(permissions): fix public link sharing of docs"
date: 2026-01-27
area: "permissions"
crates: []
paths:
  - "js/app/packages/app/component/Soup.tsx"
  - "js/app/packages/block-unknown/component/Block.tsx"
  - "js/app/packages/core/component/TopBar/ShareButton.tsx"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-0e124775055015b822196bac04d7421635befe41752d32bceaf5ab66e9215cc8.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-18d2885f4c7a6ffd835a5d661ec5e81dd143cd4a51873e92050a0beedbbb86cb.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-270c1f7ab00df1095282625b0766522d883948bc3589eb9a70fffa7787710bbf.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-530ba9c14f6f9e857023f66fa06cf632d4f2122183631ee8ae15902cd870cac3.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-5abca30105f179742a58a602030a033a255c6eb5c9ba657c4038072f974aaeaa.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-87877cda339e72a128639a459295ce165cd096206e1f17f3fa5e98c27508095f.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-aeaa28037abd84dfb5393969479d30335566b4207d7e9af61c00d31abea4a790.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-b4edf0877afce79c1811f30b172520e11c357ef671da3ae1a651be27d01984a3.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-d1d1519e0bdb30ddcbaa6d602bc04617613bb21df0e7728150e74b4125d28a59.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-d5f7d33eed11e9b58ca5b830b806700d28c3d345b03bddf1e5a290f84072571d.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-fab2fcdcfa7c81426ffddfb934b7c5eade3811d3ec8b5ab962c3dc9fd7886e9b.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-fef80a0b809980ea8efbf49087aff2dd8c12edd081ad759855474fd9a4d1916d.json"
  - "rust/cloud-storage/macro_db_client/justfile"
  - "rust/cloud-storage/macro_db_client/src/share_permission/access_level/chat.rs"
  - "rust/cloud-storage/macro_db_client/src/share_permission/access_level/document.rs"
  - "rust/cloud-storage/macro_db_client/src/share_permission/access_level/project.rs"
  - "rust/cloud-storage/macro_db_client/src/share_permission/access_level/thread.rs"
  - "rust/cloud-storage/macro_middleware/Cargo.toml"
  - "rust/cloud-storage/macro_middleware/src/cloud_storage/ensure_access/document.rs"
  - "rust/cloud-storage/macro_middleware/src/cloud_storage/ensure_access/mod.rs"
  - "rust/cloud-storage/model/Cargo.toml"
  - "rust/cloud-storage/model_user/src/axum_extractor.rs"
severity: user-facing
source: enriched
---

# fix(permissions): fix public link sharing of docs

[#1200](https://github.com/macro-inc/macro/pull/1200), merged 2026-01-27.

## Symptom

Signed-out visitors could not open publicly shared documents.

## Root cause

The backend extractors and permission checks did not account for anonymous access. `Soup.tsx` redirected signed-out viewers away even with a document open, and `ShareButton.tsx` built links from item types that were invalid block routes.

## Fix

Allow anonymous access in the public permission paths under `rust/cloud-storage/macro_db_client/src/share_permission/access_level/`. Keep the route open when Soup detects a document split, and build the share link from the block name or alias in `ShareButton.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
