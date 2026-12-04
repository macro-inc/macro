---
pr: 10330
title: "fix(web): keep other branches' cached test transforms from failing tests"
date: 2026-11-12
area: "web"
crates:
  - "ai-editing-worker"
  - "code-mode-sdk"
  - "collaboration"
  - "email-renderer"
  - "graphics"
  - "loro-mirror"
  - "machine"
  - "marketing"
  - "mcp-chatgpt-worker"
  - "observability"
  - "sdk-docs"
  - "sdk-mcp"
  - "spreadsheet"
  - "web"
paths:
  - "apps/marketing/package.json"
  - "apps/web/package.json"
  - "apps/web/vitest.config.ts"
  - "bun.lock"
  - "nix-support/node_modules-hashes.json"
  - "packages/code-mode-sdk/package.json"
  - "packages/collaboration/package.json"
  - "packages/email-renderer/package.json"
  - "packages/graphics/package.json"
  - "packages/loro-mirror/package.json"
  - "packages/machine/package.json"
  - "packages/observability/package.json"
  - "packages/sdk-docs/package.json"
  - "packages/sdk-mcp/package.json"
  - "packages/spreadsheet/package.json"
  - "services/ai-editing-worker/package.json"
  - "services/mcp-chatgpt-worker/package.json"
severity: user-facing
source: backfilled
---

# fix(web): keep other branches' cached test transforms from failing tests

[#10330](https://github.com/macro-inc/macro/pull/10330), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

`Web App / Test (n/6)` keeps Vitest's filesystem module cache on a Namespace
volume that every branch shares (`VITEST_MODULE_CACHE_DIR`). Vitest 5.0.1 keys
a cached transform on the module's path and its own source only, but two kinds
of transform depend on other files too:

- **`import.meta.glob`.** Vitest skips the cache for a module whose source
  contains `import.meta.glob(`, but a typed call (`import.meta.glob<T>(`) does
  not match, so the expanded list of matched files was cached.
  `notification-event-coverage.test.ts` globs the generated
  `notifEventOneOf*Tag.ts` schemas. A branch with one more generated event
  cached a transform importing a file other branches lack, and unrelated PRs
  failed with
  `Cannot find module '/src/lib/service-clients/service-notification/generated/schemas/notifEventOneOfSevenoneTag.ts'`
  ([run](https://github.com/macro-inc/macro/actions/runs/43064110470/job/130674455221),
  [run](https://github.com/macro-inc/macro/actions/runs/43068073874),
  [run](https://github.com/macro-inc/macro/actions/runs/43069827709), and twice
  on #10183). `i18n.test.ts`, `ui-gallery/registry.ts` and
  `IconSystemGallery.tsx` use typed globs too.
- **Import resolution.** A cached transform embeds the file each import
  resolved to. When a dependency moves while its importer's text stays the
  same (`dep.ts` → `dep/index.ts`, `.ts` → `.tsx`), the importer's cached
  transform still imports the old path, in any branch that reuses it.

Reproduced locally by populating a cache from one tree and running the same
test from another tree against that cache:

```sh
# glob: run once with an extra generated tag file, then without it
sed 's/Twonine/Sevenone/g' $SCHEMAS/notifEventOneOfTwonineTag.ts > $SCHEMAS/notifEventOneOfSevenoneTag.ts
VITEST_MODULE_CACHE_DIR=$CACHE bunx vitest run --fsModuleCache --project notifications src/features/notifications/tests/notification-event-coverage.test.ts
rm $SCHEMAS/notifEventOneOfSevenoneTag.ts
VITEST_MODULE_CACHE_DIR=$CACHE bunx vitest run --fsModuleCache --project notifications src/features/notifications/tests/notification-event-coverage.test.ts

# resolution: a test importing './dep', run with dep.ts, then with dep/index.ts
```

| Second run, same cache | Vitest 5.0.1 (main) | Vitest 5.1.0 (this PR) |
| --- | --- | --- |
| glob test without the extra tag file | `FAIL`: `Cannot find module '…/notifEventOneOfSevenoneTag.ts'` | 72 passed |
| importer after `dep.ts` → `dep/index.ts` | `FAIL`: `Cannot find module '…/dep.ts'` | passed |

## Fix

Vitest fixed both upstream: 5.0.3 re-resolves a cached module's imports when
reading it and retransforms the module if any no longer resolves to the same
file, and 5.1.0 skips the cache for typed `import.meta.glob` (and for template
dynamic imports, which Vite expands into globs). With 5.1.0 every glob module
above is logged as "bailed out because it has a glob import".

The shared cache stays: in CI a warm shard takes about 78 s and a cold one
about 90–100 s (numbers below).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
