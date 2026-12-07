---
pr: 2796
title: "fix(documents): ai cant see comments on tasks"
date: 2026-04-23
area: "documents"
crates: []
paths:
  - "js/app/packages/service-clients/service-cognition/generated/tools/schemas.ts"
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "rust/cloud-storage/documents/.sqlx/query-06a72bfcfbcc5f5bbed6cd093436309607f9375d2ba7b151e9dc1a8493f88e44.json"
  - "rust/cloud-storage/documents/.sqlx/query-0c0d2d2d944ff26d1b60d890ffb5becd7ce6250a3becf484a65ecfa99a0c0d2d.json"
  - "rust/cloud-storage/documents/.sqlx/query-1b7983a9a8a54322fd63d2bf169f27b45f853652a757123e3508017861b5c7c6.json"
  - "rust/cloud-storage/documents/.sqlx/query-270cd8ae6b47508cb7e4e920bd76cb0f6177d685bddedb06f1892d0014af6f01.json"
  - "rust/cloud-storage/documents/.sqlx/query-279926d74db34fd618a6b507e2ec60160ef8399af5cfa11393a2e1e8d9762d65.json"
  - "rust/cloud-storage/documents/.sqlx/query-317f05707fdc73269f3017a3bb96d55b7327338bf5e52dfaad106b4b492cbb8e.json"
  - "rust/cloud-storage/documents/.sqlx/query-3293eab63193f1b3822a59e9a6a9621520f26e6ec8248abed103985281ef7ff1.json"
  - "rust/cloud-storage/documents/.sqlx/query-3357165799ff1f7bf1de3891174668e0ab16c64bd9dfc905213681e6021474fa.json"
  - "rust/cloud-storage/documents/.sqlx/query-36dfcf982834f117d97d1ba332be6784c946f05120c7c228ff258389ceba97a1.json"
  - "rust/cloud-storage/documents/.sqlx/query-377f7c130cc3d834870fa692f5ba36d070bce17512b9ab348d0cb40ebe4d1b08.json"
  - "rust/cloud-storage/documents/.sqlx/query-37b5168f739c490a3373c65eab35f247a34af0a8e659cbad61cb99e3094e5a60.json"
  - "rust/cloud-storage/documents/.sqlx/query-41de07226ced9b95c7419c9e6d5d9bd9c5890cf1c144f0f8905664cd72c7f132.json"
  - "rust/cloud-storage/documents/.sqlx/query-46ffaa1a906d49a47c765c9c03d89e50037adc4b72c364bdb4282ab0c8cf1237.json"
  - "rust/cloud-storage/documents/.sqlx/query-48697f17a7121986cc770d6698fbca7bf107ae20dbadbf64a7799ab162b2feb4.json"
  - "rust/cloud-storage/documents/.sqlx/query-4e096eb7d3c507e3647685073fba7b3f36ef0e70c887db31f5cc5a8eb8ee1844.json"
  - "rust/cloud-storage/documents/.sqlx/query-5915728325fe5163ae5f18a99350e0cb5153d368eceb75d03b4cf1adfd1f58bf.json"
  - "rust/cloud-storage/documents/.sqlx/query-5b17a30f841372cce9989af409baf993e24bfe90d3a3553f6851b3e92c8540eb.json"
  - "rust/cloud-storage/documents/.sqlx/query-5ffee439386fd24fee2bfa20caa76b882f5be1d44a2a06a71783418fc5ef381b.json"
  - "rust/cloud-storage/documents/.sqlx/query-621186dcec072b603a5f3d7b9e987a1638589d539c60d9dc5c2ab0865ff062d6.json"
  - "rust/cloud-storage/documents/.sqlx/query-625ee33d48768e369ee1fe3abe27811ad04313b1aa31f4b51abe5fd3bf569674.json"
  - "rust/cloud-storage/documents/.sqlx/query-63ca13cc79c27b5267ebbf53491b657ca7671e1ab9d1a4691372693a9f9a4ff8.json"
  - "rust/cloud-storage/documents/.sqlx/query-6ff2b4ae4df25f6fe125338e274f4149fe8829da208e8689ccd7e2154e8d7136.json"
  - "rust/cloud-storage/documents/.sqlx/query-7078d46dbcbe1c4201bcb4f63d98400d28bde0e2c3af5211a83a01165f751029.json"
  - "rust/cloud-storage/documents/.sqlx/query-73c67fbf678e1479d528adcc5bea7da3261d0a04e24cc16f96ec9f2dea3b2e98.json"
  - "rust/cloud-storage/documents/.sqlx/query-74d33764e454fb9ab4f2775974462d6fdb092bffc720d929de5e7b50ecef5139.json"
  - "rust/cloud-storage/documents/.sqlx/query-7617f808df94ffe77c8195a911ee6b230a21fe9935e099d1310d244248ca253a.json"
  - "rust/cloud-storage/documents/.sqlx/query-765650cab2b1a1d1abe6ca406438bf48968cebebc7316b87b192d649e096cd67.json"
  - "rust/cloud-storage/documents/.sqlx/query-78f1cf9da464937604c1a2d5115c014cab9de72bd88605ff47a316baa2c7acc2.json"
  - "rust/cloud-storage/documents/.sqlx/query-7c0b9d645a85e30577377e4d8c8a8f976e86c6251e12517a2b1e14d525e09198.json"
  - "rust/cloud-storage/documents/.sqlx/query-7ccdaab5873129437c98581ac37eb4148255b83e18fad15349d06c54040fd6cc.json"
  - "rust/cloud-storage/documents/.sqlx/query-86eee52e30e4168f4a7f319d1dcaa59144a5b3269120df892f161c74b5fe7436.json"
  - "rust/cloud-storage/documents/.sqlx/query-92edc80110af7b96f7f908989461a4abb11652671a95454969369a0484ed9239.json"
  - "rust/cloud-storage/documents/.sqlx/query-94c019227741f6c4fe8411454cb7c0a3a97e5594c29f11fa893238656e161ff1.json"
  - "rust/cloud-storage/documents/.sqlx/query-a0046a263c572915a8e14a8ac70479f1ba89549f1930f571bf278fcfe259cfd1.json"
  - "rust/cloud-storage/documents/.sqlx/query-a5d9f358b5382c0eaed918f903bc6aa328f527e6e47d649c37dfcf1c9f3a7139.json"
  - "rust/cloud-storage/documents/.sqlx/query-a94e5ac730ba6bdb11e9b27b11babb1552e787c0920e1102882acc4381245f24.json"
  - "rust/cloud-storage/documents/.sqlx/query-ac30668bed9f5d19db9e0a0cacda6ee156a13fae34c5ccb129794c9d16e95e10.json"
  - "rust/cloud-storage/documents/.sqlx/query-b1ca353c3b2a80e3dadf3415cc79d4a08684a7a76ecaf47edfc5bedf5a0e1815.json"
  - "rust/cloud-storage/documents/.sqlx/query-b3f9f3696438bd2ad8754650d87d7bbf32e70d3d173a748a07eacdb4e42841eb.json"
  - "rust/cloud-storage/documents/.sqlx/query-b56786cafd46e138a172ca008f6586c551794b50c95616b56b7c94ac7c2d4524.json"
  - "rust/cloud-storage/documents/.sqlx/query-b6705d3675950d0bbbd4a0ba10f7716a24694cfd98741fc0508d607684b1c8a9.json"
  - "rust/cloud-storage/documents/.sqlx/query-b9fc3c761760c8e3d0013e064f23a9ad1f17396c8f5f91e9cc27e2ba9ba02157.json"
  - "rust/cloud-storage/documents/.sqlx/query-bdb882d426cf81329dd6d824a5d945cfd0ea2fffa26b5324ef641dfe3e304682.json"
  - "rust/cloud-storage/documents/.sqlx/query-c8f152fcf66d2a28cb74bd5e5bd00494b195ba6fa890f7ed840a04dc49088476.json"
  - "rust/cloud-storage/documents/.sqlx/query-cac5e246875c3539f7a03cee8271708be47a56582c2f0323716f206ab905a580.json"
  - "rust/cloud-storage/documents/.sqlx/query-cd2ae30f38c8fd4467fafbf57d515e303d2c5bed1c53a5c1cf255a172defa46c.json"
  - "rust/cloud-storage/documents/.sqlx/query-d0a3d7eadc0e7d5d469f5ae755561b859efa9b55a2b085a1f564b42024be3e92.json"
  - "rust/cloud-storage/documents/.sqlx/query-d20bc5b5dfecf0a2ef4b7d77b9090ad28584cd0a1fd24460096b6a5097a870ac.json"
  - "rust/cloud-storage/documents/.sqlx/query-db297e24e3ed1e94c27121977d81813bbe4cde5e5b7bec42e424c72db0e27e73.json"
  - "rust/cloud-storage/documents/.sqlx/query-e08bcee71072e0e693b1b3f2df39a2b9574f45847919251446878f32b9febbc2.json"
  - "rust/cloud-storage/documents/.sqlx/query-e35594f0b886c9eaba037a0b13ccb3baf21cd37b638190889fb5383180a8e437.json"
  - "rust/cloud-storage/documents/.sqlx/query-efc740cd935fb67ef5c2a75b3c37cf16bf09d6e52e5f6e5c5b107ef8244a141d.json"
  - "rust/cloud-storage/documents/.sqlx/query-f3e53dd531be738b881df199783a2beded3bd378038cbd6f012080ac77c5291b.json"
  - "rust/cloud-storage/documents/.sqlx/query-f6a7499d3079d346afe5d866734ffc5d4ac3f9f1a8c2a5714ef130e53d11145f.json"
  - "rust/cloud-storage/documents/fixtures/document_pdf_comments_and_highlights.sql"
  - "rust/cloud-storage/documents/src/domain/models.rs"
  - "rust/cloud-storage/documents/src/domain/ports.rs"
  - "rust/cloud-storage/documents/src/domain/service.rs"
  - "rust/cloud-storage/documents/src/inbound/toolset/read_content.rs"
  - "rust/cloud-storage/documents/src/outbound/pg_document_repo.rs"
  - "rust/cloud-storage/documents/src/outbound/pg_document_repo/tests.rs"
  - "rust/cloud-storage/github/src/domain/service/sync/test.rs"
severity: user-facing
source: enriched
---

# fix(documents): ai cant see comments on tasks

[#2796](https://github.com/macro-inc/macro/pull/2796), merged 2026-04-23.

## Symptom

The AI document-reading tool could omit comments attached to tasks.

## Root cause

The document service and repository did not expose threaded document comments to the read-content tool.

## Fix

`documents/src/domain/ports.rs` adds `get_document_comments`, and the document service resolves it through the entity access receipt. The patch updates `read_content.rs` and the generated tool schemas alongside the new comment models.

## How it was found

_not recorded_

## Prevention

`documents/src/outbound/pg_document_repo/tests.rs` adds repository coverage using `documents/fixtures/document_pdf_comments_and_highlights.sql`.

## Prior art

None found.
