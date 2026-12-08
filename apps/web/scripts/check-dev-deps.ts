// Fails when the dev server's dependency optimizer would find a dependency
// only after its startup scan. Such a dependency makes a cold `bun run dev`
// bundle dependencies again partway through the first page load and, when the
// new bundle changes chunks the page already loaded, reload the page (the
// "optimized dependencies changed. reloading" line).
//
// It starts the dev server on an empty optimizer cache, waits for the startup
// scan, then transforms every module the app's HTML entries reach: static and
// dynamic imports and worker entries, so every route and lazily opened view.
// Each bare import the scan missed is registered with the optimizer as the
// browser's request would. Fix one with `optimizeDeps.entries` (an entry point
// the scan does not follow) or `optimizeDeps.include` in vite.base.ts.
//
// usage: bun scripts/check-dev-deps.ts

import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join, resolve } from 'node:path';
import { createServer } from 'vite';

/** Module requests that do not run through import analysis. */
const NOT_CRAWLED =
  /[?&](url|raw|inline|init)\b|\.(css|wasm|png|jpe?g|gif|webp|svg|woff2?|ttf|glb|mp4|webm|mov)(\?|$)/;
/** A `?worker&url` import is a module exporting the worker entry's URL. */
const WORKER_IMPORT = /[?&](shared)?worker\b(?!.*[?&]inline\b)/;
/** Worker entry URLs Vite writes into the module that starts the worker. */
const WORKER_URL = /["'](\/[^"']+\?worker_file[^"']*)["']/g;
const CONCURRENCY = 32;

const crawled = (url: string) => WORKER_IMPORT.test(url) || !NOT_CRAWLED.test(url);

/** The modules an HTML entry loads: module script sources, and the absolute
 * paths inline module scripts import. */
function moduleScripts(htmlPath: string): string[] {
  const html = readFileSync(htmlPath, 'utf8');
  const sources = [...html.matchAll(/<script\b[^>]*type="module"[^>]*\bsrc="([^"]+)"/g)].map(
    (match) => match[1] ?? ''
  );
  const inline = [...html.matchAll(/<script\b[^>]*type="module"[^>]*>([\s\S]*?)<\/script>/g)]
    .flatMap((match) => [
      ...(match[1] ?? '').matchAll(/(?:\bfrom|\bimport\s*\(?)\s*["'](\/[^"']+)["']/g),
    ])
    .map((match) => match[1] ?? '');
  return [...sources, ...inline];
}

function errorLine(error: unknown): string {
  return error instanceof Error ? (error.message.split('\n')[0] ?? '') : String(error);
}

async function main() {
  const root = resolve(import.meta.dirname, '..');
  const cacheDir = mkdtempSync(join(tmpdir(), 'check-dev-deps-'));
  const server = await createServer({
    root,
    configFile: join(root, 'vite.config.ts'),
    cacheDir,
    logLevel: 'warn',
    server: { middlewareMode: true, hmr: false, watch: null },
  });

  try {
    const client = server.environments.client;
    const optimizer = client.depsOptimizer;
    if (!optimizer) throw new Error('the dev server has no dependency optimizer');

    await optimizer.init();
    await optimizer.scanProcessing;
    const scanned = new Set([
      ...Object.keys(optimizer.metadata.optimized),
      ...Object.keys(optimizer.metadata.discovered),
    ]);

    const htmlEntries = Object.values(
      (client.config.build.rolldownOptions.input ?? {}) as Record<string, string>
    );
    const pending = htmlEntries.flatMap(moduleScripts);
    const seen = new Set(pending);
    /** Optimized dependency file name -> modules that import it. */
    const importers = new Map<string, string[]>();
    const failures: string[] = [];

    const visit = async (url: string) => {
      let code: string;
      try {
        const result = await client.transformRequest(url);
        if (!result) return;
        code = result.code;
      } catch (error) {
        failures.push(`${url}: ${errorLine(error)}`);
        return;
      }

      // The module graph also holds files a plugin only watches (the sources
      // `virtual:sandboxed-frame` bundles into a string); the browser requests
      // only the URLs the served code names.
      const node = await client.moduleGraph.getModuleByUrl(url);
      const imported = [...(node?.importedModules ?? [])]
        .map((module) => module.url)
        .filter((importedUrl) => code.includes(importedUrl));
      const workers = [...code.matchAll(WORKER_URL)].map((match) => match[1]);

      for (const next of [...imported, ...workers]) {
        if (optimizer.isOptimizedDepUrl(next)) {
          const file = basename(next.split('?')[0] ?? next);
          importers.set(file, [...(importers.get(file) ?? []), url]);
          continue;
        }
        if (seen.has(next) || !crawled(next)) continue;
        seen.add(next);
        pending.push(next);
      }
    };

    // Each URL is visited once, so it keys its own task.
    const running = new Map<string, Promise<void>>();
    const run = async (url: string) => {
      try {
        await visit(url);
      } finally {
        running.delete(url);
      }
    };
    while (pending.length > 0 || running.size > 0) {
      while (pending.length > 0 && running.size < CONCURRENCY) {
        const url = pending.pop() ?? '';
        running.set(url, run(url));
      }
      await Promise.race(running.values());
    }

    const { optimized, discovered } = optimizer.metadata;
    const late = Object.entries({ ...optimized, ...discovered })
      .filter(([dep]) => !scanned.has(dep))
      .map(([dep, info]) => {
        const from = importers.get(basename(info.file)) ?? [];
        return `${dep} (imported by ${from.slice(0, 3).join(', ') || 'unknown'})`;
      })
      .sort();

    console.log(
      `Crawled ${seen.size} modules from ${htmlEntries.length} HTML entries; the startup scan found ${scanned.size} dependencies.`
    );
    if (failures.length > 0) {
      // What only they import went unchecked.
      console.error(`${failures.length} modules failed to transform:`);
      for (const failure of failures.slice(0, 20)) console.error(`  ${failure}`);
      process.exitCode = 1;
    }
    if (late.length > 0) {
      console.error(
        `The dependency optimizer found ${late.length} dependencies only after its startup scan; a cold dev server bundles again, and may reload the page, when a page loads one:\n  ${late.join('\n  ')}\nAdd the entry point the scan misses to optimizeDeps.entries, or the dependency to optimizeDeps.include, in vite.base.ts.`
      );
      process.exitCode = 1;
      return;
    }
    console.log('The startup scan found every dependency.');
  } finally {
    await server.close();
    rmSync(cacheDir, { recursive: true, force: true });
  }
}

await main();
// git-branch-hmr's watch on .git/HEAD is released only when an HTTP server
// closes, and a middleware-mode server has none.
process.exit();
