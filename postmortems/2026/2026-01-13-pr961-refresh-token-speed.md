---
pr: 961
title: "fix(authentication_service): refresh token speed"
date: 2026-01-13
area: "authentication_service"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/authentication_service/src/api/jwt/refresh.rs"
  - "rust/cloud-storage/macro_auth/Cargo.toml"
  - "rust/cloud-storage/macro_auth/src/middleware/decode_jwt.rs"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-0e124775055015b822196bac04d7421635befe41752d32bceaf5ab66e9215cc8.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-12a8e0cf51f4192305347c6be6f54282949286944da44b9f779b351e5e84d164.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-1305807f9cc4251bd612a2f47f310119e5e37b433fa6c8333c19d4b777c74924.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-1435acbba365796ddcb6ddbef86f4ebf664cffc44082996f6b60a60373c28f75.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-1514983363d7a71b57b4f4dee4b47a5091a45a17b31ead1f87bb9b556986ec8e.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-15d0de62c1b856181f4263b8ba43424a41e718199ca502a49ccfc1cd167bf72b.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-18d2885f4c7a6ffd835a5d661ec5e81dd143cd4a51873e92050a0beedbbb86cb.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-1c9beb8a6be94cbf27a4bb37f987c50a4663132683114b65862ea6c2985d5f7e.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-2520a37468ab2cc6b065770204ae54cff27a629c58e728248c6f6f4709080850.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-270c1f7ab00df1095282625b0766522d883948bc3589eb9a70fffa7787710bbf.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-38bcd793812c154a030d2395ba89c8f8adc7e9bbc367ea4d85fa64457adb5093.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-3c3526612a289e3264514c0e5b3d448f8456725ea3cc7d3d33019b75f0807ba7.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-525a4d2d25f82184315ad5a3171ae877ea14dea08cba19b8e8f8e7cc1fab4835.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-530ba9c14f6f9e857023f66fa06cf632d4f2122183631ee8ae15902cd870cac3.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-59282bf7aef3d189bdede3680ba378d60075ee1bae28149db3d5eadd855f6cc7.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-63492b018803ce26db5891964a0f52f37d2f54bd8243265c6561f4423af8617c.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-68c3fd0dca67ebc52afaf8a1ebca21f70a35a36e43b9f3124f1be0507c4c9f28.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-6b56c6a7b38085081264b04cc4f37441c32249d20e9b6244387a31910b70cc45.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-715dbd2005cf827f430c9f1365554541bbd5d375c76c9d8ef022750bb306b9d8.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-7ac12a2efeec0505ac3b4c04459cd29700b18bcb12c81118c1a13b5c8a58a104.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-7cf3466b91ebd6cac2a24f566c4a95d63161e8787db7d7552b42a7a0b7e341ea.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-80bdc9137502be2a226585bf56f640ea79e47aabf113c821e2abdfaa94005506.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-85c9d9605877ccafd562ac4a30e6cb7733416c77fbcb0086396777b65e0857af.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-9c006241d51a2d4bdedf1cf4000c705b20db30df5bf7f541d0b01d224f1505df.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-9cd40fbb1ade51e9e0d49792839d1a363cada017252a6f653c2272608189bcc4.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-a1a771d0bf1cec19cb50f9e0cf26f412a7a9f7f4e88cbe8470a11664934c61d5.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-ad38f25dbef83e91f225a7a8ec390faa2c11cce3824757aaf19fafcbc909b725.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-b4edf0877afce79c1811f30b172520e11c357ef671da3ae1a651be27d01984a3.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-c2fdddfd2d07ccb82539a834a9c564f79bb1c6862ac65929ad3268a74b0e8cfd.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-c578035fe707a542b4d4836ba2cf62d20bec24f04957422f3066b39c9a02ec44.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-ca6bca52697da1ef1b6bb702496b1dea573d8eb020c8f005dd620d1c334549b3.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-cd39c593bdca8f628570365a8aa6787d34173da3b114c61b2cddc69b7d197819.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-ce3155fe8b0b0c44b0e20c06db015fc4ce088c97401b4d5264077bd4852c95a4.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-cfbec090ff3b62415ec0c215aa52bdafe162fb8c8fd217a8fcaf613e39525b0f.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-d1d1519e0bdb30ddcbaa6d602bc04617613bb21df0e7728150e74b4125d28a59.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-d67b71dadd6c5d7467fd2c5e49065f998ba9f364b2d5c8d5d6fca37d03990b3a.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-de9cdba9742afd09f855fb6b9326acf99fd35ea8b93c5e5b0f8ca3eb6f0d6e73.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-e4fe26b8ea99777cb6a64d01d33a5d55d73accfb22345d129d012703e65488d3.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-ea8ca1cc2c2685b94ff8138dbf7c02b4f24ed69045afabdea66a759c5e0e32c4.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-f2d5d7aea9918978cd69c14f8afe24156c2fa387e001ee8eaf57e4a70a106069.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-f7bfffb9ab023321ee3ceb8b86196bd279eec8c695dec232b06823fe017edd83.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-f8d2e1308363b6d79f351d8b03a0bc80c22da3074b2ce909d51cec1f8f5db0f1.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-fa73020f419314824e047eb67bd8dc94a443790ba5ec74410e1ca5e0aa98b577.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-fab2fcdcfa7c81426ffddfb934b7c5eade3811d3ec8b5ab962c3dc9fd7886e9b.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-fc8f1f0f54cc0cd5e2ed8071c36c5eb3e42857a64e07b78e66e0e044516512d4.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-fef80a0b809980ea8efbf49087aff2dd8c12edd081ad759855474fd9a4d1916d.json"
  - "rust/cloud-storage/macro_db_client/src/advisory_lock/mod.rs"
  - "rust/cloud-storage/macro_db_client/src/advisory_lock/test.rs"
  - "rust/cloud-storage/macro_db_client/src/lib.rs"
severity: user-facing
source: enriched
---

# fix(authentication_service): refresh token speed

[#961](https://github.com/macro-inc/macro/pull/961), merged 2026-01-13.

## Symptom

Token refreshes slowed down when several calls reached the identity provider at once.

## Root cause

The refresh handler in `rust/cloud-storage/authentication_service/src/api/jwt/refresh.rs` allowed concurrent refresh requests for the same user to call the provider.

## Fix

Use a per-user transaction-scoped advisory lock through `try_acquire_user_refresh_xact_lock`. Return HTTP 429 when another transaction holds the lock.

## How it was found

_not recorded_

## Prevention

Add SQLx coverage for acquisition, concurrent contention, and release on commit in `rust/cloud-storage/macro_db_client/src/advisory_lock/test.rs`.

## Prior art

None found.
