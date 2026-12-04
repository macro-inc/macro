---
pr: 4483
title: "fix(codegen): regenerate graphql.ts after gen-api cloud-storage step"
date: 2026-07-03
area: "codegen"
crates: []
paths:
  - "js/app/codegen.ts"
  - "js/app/packages/queries/soup/graphql-ast.ts"
  - "js/app/packages/service-clients/service-storage/graphql-soup.ts"
  - "js/app/packages/service-clients/service-storage/graphql/generated/graphql.ts"
severity: user-facing
source: enriched
---

# fix(codegen): regenerate graphql.ts after gen-api cloud-storage step

[#4483](https://github.com/macro-inc/macro/pull/4483), merged 2026-07-03.

## Symptom

Web app typecheck CI failed on PRs touching cloud-storage Rust files because the generated GraphQL client was deleted during schema generation.

## Root cause

`generate-api-schema.ts` cleared the storage client's `generated/` tree. Its Orval step did not recreate the GraphQL output stored there.

## Fix

`codegen.ts` moves the generated GraphQL client under `graphql/generated/`, outside Orval's output tree. `graphql-ast.ts` and `graphql-soup.ts` import it from the new location.

## How it was found

Two unrelated PRs reproduced the same CI failure after API schema generation.

## Prevention

No new regression test added.

## Prior art

- [#4405](https://github.com/macro-inc/macro/pull/4405): Introduced GraphQL code generation into the directory cleared by Orval.
